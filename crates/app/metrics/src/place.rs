//! A place in what a program answers, such as `/orders/items/*/shop`: what stands there, and how much
//! each of it counts for.
use std::collections::BTreeMap;

use ::program::{Error, invalid};
use serde_json::Value;

use crate::spread::Buckets;

const EACH: &str = "*";
const NEXT: &str = "next";
const NOBODY: &str = "-";

/// Through which of each list something was reached.
type Through = Vec<usize>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Place {
    steps: Vec<String>,
}

impl Place {
    pub(crate) fn read(written: &str) -> Result<Place, Error> {
        let Some(steps) = written.strip_prefix('/') else {
            return Err(invalid(format!(
                "a place begins with a slash, as /orders/items does, and {written:?} does not"
            )));
        };
        Ok(Place {
            steps: steps.split('/').map(str::to_owned).collect(),
        })
    }

    pub(crate) fn in_a_schema(&self) -> String {
        let steps = self.steps.iter().map(|step| match step.as_str() {
            EACH => "0",
            step => step,
        });
        steps.collect::<Vec<_>>().join(".")
    }

    pub(crate) fn answer(&self) -> &str {
        self.steps.first().map_or("", String::as_str)
    }

    pub(crate) fn is_of_each(&self) -> bool {
        self.steps.iter().any(|step| step == EACH)
    }

    fn lists(&self) -> &[String] {
        let last = self.steps.iter().rposition(|step| step == EACH);
        &self.steps[..last.map_or(0, |last| last + 1)]
    }

    pub(crate) fn is_beside(&self, other: &Place) -> bool {
        other.steps.starts_with(self.lists())
    }

    fn reach<'v>(&self, answer: &'v Value) -> Vec<(Through, &'v Value)> {
        let mut found = Vec::new();
        reach(answer, &self.steps, &mut Vec::new(), &mut found);
        found
    }

    pub(crate) fn lists_on_the_way(&self) -> impl Iterator<Item = Place> {
        let ends = (0..self.steps.len()).filter(|at| self.steps[*at] == EACH);
        let whole = self.steps.last().filter(|step| *step != EACH);
        let ends = ends.chain(whole.map(|_| self.steps.len()));
        ends.map(|end| Place {
            steps: self.steps[..end].to_vec(),
        })
    }

    pub(crate) fn parent(&self) -> Option<Place> {
        let (_, steps) = self.steps.split_last()?;
        (!steps.is_empty()).then(|| Place {
            steps: steps.to_vec(),
        })
    }

    pub(crate) fn goes_on(&self, answer: &Value) -> bool {
        let pages = self.reach(answer).into_iter();
        let mut next = pages.filter_map(|(_, page)| page.get(NEXT));
        next.any(|next| !next.is_null())
    }

    pub(crate) fn answered_instead(&self, answer: &Value) -> Option<String> {
        match answer {
            Value::Object(fields) if fields.contains_key(self.answer()) => None,
            Value::Object(fields) => Some(fields.keys().cloned().collect::<Vec<_>>().join(", ")),
            other => Some(other.to_string()),
        }
    }
}

fn reach<'v>(
    value: &'v Value,
    steps: &[String],
    through: &mut Through,
    found: &mut Vec<(Through, &'v Value)>,
) {
    let Some((step, rest)) = steps.split_first() else {
        found.push((through.clone(), value));
        return;
    };
    if step != EACH {
        let part = match value {
            Value::Array(items) => step.parse().ok().and_then(|at: usize| items.get(at)),
            other => other.get(step),
        };
        if let Some(part) = part {
            reach(part, rest, through, found);
        }
        return;
    }
    for (at, item) in value.as_array().into_iter().flatten().enumerate() {
        through.push(at);
        reach(item, rest, through, found);
        through.pop();
    }
}

fn amount(value: &Value, is_each: bool) -> Result<Option<u64>, String> {
    let one = match is_each {
        true => Ok(Some(1)),
        false => Err(format!(
            "{value} stands there, which is neither a number nor a list. To count each of a list, end the place in /*"
        )),
    };
    match value {
        Value::Null => Ok(None),
        Value::Bool(yes) => Ok(Some(u64::from(*yes))),
        Value::Array(items) => Ok(Some(items.len() as u64)),
        Value::Number(number) => whole(number)
            .map(Some)
            .ok_or_else(|| format!("{number} is below zero, and a figure is not")),
        Value::String(text) => match text.parse::<u128>() {
            Ok(number) if !is_each => Ok(Some(u64::try_from(number).unwrap_or(u64::MAX))),
            _ => one,
        },
        Value::Object(_) => one,
    }
}

fn whole(number: &serde_json::Number) -> Option<u64> {
    let rounded = || number.as_f64().filter(|number| *number >= 0.);
    number
        .as_u64()
        .or_else(|| rounded().map(|number| number.round() as u64))
}

fn called(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => NOBODY.to_owned(),
        Value::Object(one) if one.len() == 1 => one.keys().cloned().collect(),
        other => other.to_string(),
    }
}

fn named<'v>(answer: &'v Value, at: &Place, thing: Option<&Place>) -> Vec<(String, &'v Value)> {
    let names: Option<BTreeMap<Through, String>> = thing.map(|thing| {
        let named = thing.reach(answer).into_iter();
        named
            .map(|(through, name)| (through, called(name)))
            .collect()
    });
    let found = at.reach(answer).into_iter().map(|(through, value)| {
        let name = match &names {
            None => String::new(),
            Some(names) => {
                let mut around = (0..=through.len()).rev().map(|lists| &through[..lists]);
                let name = around.find_map(|around| names.get(around));
                name.cloned().unwrap_or_else(|| NOBODY.to_owned())
            }
        };
        (name, value)
    });
    found.collect()
}

/// How two of one thing come together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Together {
    Added,
    Least,
}

pub(crate) fn amounts(
    answer: &Value,
    at: &Place,
    thing: Option<&Place>,
    together: Together,
) -> Result<BTreeMap<String, u64>, String> {
    let mut amounts = BTreeMap::new();
    let is_a_sum = (together == Together::Added) & thing.is_none() & at.is_of_each();
    if is_a_sum {
        amounts.insert(String::new(), 0);
    }
    let is_each = at.steps.last().is_some_and(|step| step == EACH);
    for (name, value) in named(answer, at, thing) {
        let Some(amount) = amount(value, is_each)? else {
            continue;
        };
        let so_far = amounts.entry(name);
        let so_far = so_far.or_insert(match together {
            Together::Added => 0,
            Together::Least => u64::MAX,
        });
        *so_far = match together {
            Together::Added => so_far.saturating_add(amount),
            Together::Least => amount.min(*so_far),
        };
    }
    Ok(amounts)
}

pub(crate) fn spreads(
    answer: &Value,
    at: &Place,
    thing: Option<&Place>,
) -> Result<BTreeMap<String, Buckets>, String> {
    let mut spreads: BTreeMap<String, Buckets> = BTreeMap::new();
    for (name, value) in named(answer, at, thing) {
        let buckets: Option<Vec<(u16, u64)>> =
            serde_json::from_value(value.clone()).map_err(|_| {
                format!("{value} stands there, which is no list of [bucket, count] as abi's Spread keeps one")
            })?;
        let spread = spreads.entry(name).or_default();
        for (bucket, held) in buckets.unwrap_or_default() {
            let so_far = spread.entry(bucket).or_default();
            *so_far = so_far.saturating_add(held);
        }
    }
    Ok(spreads)
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use serde_json::json;

    use super::{Buckets, Place, Together, amounts, spreads};

    fn place(written: &str) -> Place {
        Place::read(written).unwrap()
    }

    fn read(at: &str, thing: Option<&str>, together: Together) -> Vec<(String, u64)> {
        let answer = json!({ "orders": {
            "items": [
                { "shop": "Mill", "state": "waiting", "lines": [{ "cost": 3 }, { "cost": 4 }], "placed": 90 },
                { "shop": "Quay", "state": { "sent": { "by": 7 } }, "lines": [], "placed": 40 },
                { "shop": "Mill", "state": "waiting", "lines": [{ "cost": 5 }], "placed": 60 },
            ],
            "next": null,
        } });
        let thing = thing.map(place);
        let amounts = amounts(&answer, &place(at), thing.as_ref(), together).unwrap();
        amounts.into_iter().collect()
    }

    fn all(amounts: &[(&str, u64)]) -> Vec<(String, u64)> {
        let owned = amounts
            .iter()
            .map(|(name, amount)| ((*name).to_owned(), *amount));
        owned.collect()
    }

    #[test]
    fn an_answer_is_counted_by_any_word_in_it() {
        let added = Together::Added;
        let by = |thing| Some(thing);
        assert_eq!(read("/orders/items", None, added), all(&[("", 3)]));
        assert_eq!(
            read("/orders/items/*", by("/orders/items/*/state"), added),
            all(&[("sent", 1), ("waiting", 2)])
        );
        assert_eq!(
            read(
                "/orders/items/*/lines/*/cost",
                by("/orders/items/*/shop"),
                added
            ),
            all(&[("Mill", 12)])
        );
        assert_eq!(read("/orders/items/*/lines", None, added), all(&[("", 3)]));
        assert_eq!(
            read("/orders/items/*/placed", None, Together::Least),
            all(&[("", 40)])
        );
    }

    #[test]
    fn spreads_of_things_called_alike_are_added_up_by_bucket() {
        let answer = json!({ "orders": [
            { "shop": "Mill", "packed": [[80, 2], [81, 1]] },
            { "shop": "Quay", "packed": null },
            { "shop": "Mill", "packed": [[81, 4]] },
        ] });
        let read = |at: &str| spreads(&answer, &place(at), Some(&place("/orders/*/shop")));
        let packed = read("/orders/*/packed").unwrap();
        let buckets = |held: &[(u16, u64)]| held.iter().copied().collect::<Buckets>();
        assert_eq!(packed["Mill"], buckets(&[(80, 2), (81, 5)]));
        assert_eq!(packed["Quay"], buckets(&[]));
        assert!(
            read("/orders/*/shop")
                .unwrap_err()
                .contains("[bucket, count]")
        );
    }

    #[test]
    fn a_place_knows_the_lists_it_goes_through() {
        let lists = |written: &str| -> Vec<Place> { place(written).lists_on_the_way().collect() };
        assert_eq!(
            lists("/orders/items/*/lines/*"),
            [place("/orders/items"), place("/orders/items/*/lines")]
        );
        assert_eq!(
            lists("/orders/items/*/cost"),
            [place("/orders/items"), place("/orders/items/*/cost")]
        );
        let page = place("/orders/items").parent().unwrap();
        assert!(page.goes_on(&json!({ "orders": { "items": [], "next": "0a" } })));
        assert!(!page.goes_on(&json!({ "orders": { "items": [], "next": null } })));
        assert_eq!(place("/orders").parent(), None);
    }

    #[test]
    fn what_is_no_amount_says_so() {
        let answer = json!({ "order": { "shop": "Mill", "owed": -3 } });
        let read = |at: &str| amounts(&answer, &place(at), None, Together::Added).unwrap_err();
        assert!(read("/order/shop").contains("neither a number nor a list"));
        assert!(read("/order/owed").contains("below zero"));
    }
}

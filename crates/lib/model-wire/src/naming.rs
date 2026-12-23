//! How a provider's models are shown to a person: each family its naming knows by its latest
//! release first (`Opus 4.1`), in the catalog's order, then every other model as the provider
//! named it, and what a new team starts on. A provider's naming lives with its ways in its adapter.
use std::collections::BTreeMap;

use crate::sign_in::{Naming, OFFERINGS, offering};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Model<'a> {
    pub provider: &'a str,
    pub id: &'a str,
    pub name: &'a str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown<'a> {
    pub model: Model<'a>,
    pub label: String,
    pub latest: bool,
}

pub fn release(naming: &Naming, text: &str) -> Option<(&'static str, Vec<u64>)> {
    let lower = text.trim().to_ascii_lowercase();
    let parts: Vec<&str> = lower.split([' ', '-', '.']).collect();
    let (family, numbers) = match parts.as_slice() {
        [prefix, rest @ ..] if *prefix == naming.prefix => match (naming.family_last, rest) {
            (true, [numbers @ .., family]) => (*family, numbers),
            (false, [family, numbers @ ..]) => (*family, numbers),
            _ => return None,
        },
        [family, numbers @ ..] => (*family, numbers),
        [] => return None,
    };
    let snapshot =
        |part: &&str| part.len() == "YYYYMMDD".len() && part.bytes().all(|b| b.is_ascii_digit());
    let numbers = match numbers {
        [version @ .., date] if naming.dated && snapshot(date) => version,
        _ => numbers,
    };
    let family = naming
        .families
        .iter()
        .copied()
        .find(|known| known.eq_ignore_ascii_case(family))?;
    let version: Vec<u64> = numbers
        .iter()
        .map(|part| part.parse().ok())
        .collect::<Option<_>>()?;
    (!version.is_empty()).then_some((family, version))
}

fn known(model: &Model) -> Option<(&'static str, Vec<u64>)> {
    let naming = offering(model.provider)?.naming.as_ref()?;
    release(naming, model.id).or_else(|| release(naming, model.name))
}

pub fn starts_on<'a>(ready: &[&'a str]) -> Option<&'a str> {
    let is_ready = |word: &str| ready.iter().copied().find(|provider| *provider == word);
    let known = (OFFERINGS.iter()).find_map(|offering| is_ready(offering.provider.word()));
    known.or_else(|| ready.first().copied())
}

pub fn newest<'a>(models: &[Model<'a>]) -> Option<Model<'a>> {
    shown(models).first().map(|row| row.model)
}

pub fn shown<'a>(models: &[Model<'a>]) -> Vec<Shown<'a>> {
    let mut latest: BTreeMap<&'static str, (Vec<u64>, Shown<'a>)> = BTreeMap::new();
    let mut others = Vec::new();
    for model in models {
        let Some((family, version)) = known(model) else {
            let label = match model.name.trim().is_empty() {
                true => model.id,
                false => model.name,
            };
            others.push(Shown {
                model: *model,
                label: label.to_owned(),
                latest: false,
            });
            continue;
        };
        let number: Vec<String> = version.iter().map(u64::to_string).collect();
        let row = Shown {
            model: *model,
            label: format!("{family} {}", number.join(".")),
            latest: true,
        };
        let newer = latest.get(family).is_none_or(|(best, _)| *best < version);
        if !newer {
            others.push(Shown {
                latest: false,
                ..row
            });
        } else if let Some((_, older)) = latest.insert(family, (version, row)) {
            others.push(Shown {
                latest: false,
                ..older
            });
        }
    }
    let families = OFFERINGS
        .iter()
        .filter_map(|offering| offering.naming.as_ref())
        .flat_map(|naming| naming.families);
    let mut first: Vec<Shown<'a>> = families
        .filter_map(|family| latest.remove(family).map(|(_, row)| row))
        .collect();
    first.extend(others);
    first
}

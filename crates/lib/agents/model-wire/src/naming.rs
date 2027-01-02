//! How a provider's models are shown to a person: each family its `Naming` knows by its latest release
//! first (`Opus 4.1`), in the order the naming gives, then every other model as the provider named it.
use std::collections::BTreeMap;

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

/// How a model's id tells its family and release, so that the latest of each is shown first.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Naming {
    pub prefix: String,
    /// In the order they are shown.
    pub families: Vec<String>,
    /// Whether the family stands after the release's numbers.
    pub family_last: bool,
    /// Whether an id may end in the day it was made.
    pub dated: bool,
}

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

/// The family and the release a model's id or name says it is of.
pub fn release<'n>(naming: &'n Naming, text: &str) -> Option<(&'n str, Vec<u64>)> {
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
    let mut families = naming.families.iter();
    let family = families.find(|known| known.eq_ignore_ascii_case(family))?;
    let version: Vec<u64> = numbers
        .iter()
        .map(|part| part.parse().ok())
        .collect::<Option<_>>()?;
    (!version.is_empty()).then_some((family.as_str(), version))
}

/// The models as a person is shown them, `namings` holding what is known of each provider's names, by
/// the provider's word, in the order providers are shown.
pub fn shown<'a>(models: &[Model<'a>], namings: &[(String, Naming)]) -> Vec<Shown<'a>> {
    let mut latest: BTreeMap<(usize, usize), (Vec<u64>, Shown<'a>)> = BTreeMap::new();
    let mut others = Vec::new();
    for model in models {
        let known = namings
            .iter()
            .enumerate()
            .find_map(|(at, (provider, naming))| {
                let of_it = provider == model.provider;
                let known = of_it.then(|| known(naming, model)).flatten()?;
                Some((at, naming, known))
            });
        let Some((at, naming, (family, version))) = known else {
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
        let place = naming.families.iter().position(|known| known == family);
        let place = (at, place.unwrap_or(naming.families.len()));
        let newer = latest.get(&place).is_none_or(|(best, _)| *best < version);
        if !newer {
            others.push(Shown {
                latest: false,
                ..row
            });
        } else if let Some((_, older)) = latest.insert(place, (version, row)) {
            others.push(Shown {
                latest: false,
                ..older
            });
        }
    }
    let first = latest.into_values().map(|(_, row)| row);
    first.chain(others).collect()
}

fn known<'n>(naming: &'n Naming, model: &Model) -> Option<(&'n str, Vec<u64>)> {
    release(naming, model.id).or_else(|| release(naming, model.name))
}

pub fn newest<'a>(models: &[Model<'a>], namings: &[(String, Naming)]) -> Option<Model<'a>> {
    shown(models, namings).first().map(|row| row.model)
}

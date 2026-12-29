//! A record: the baseline JSON of an interface's borsh schema, by whose sha256 one version of the
//! interface is named, for the protocols between networks and the traits within one alike.
use borsh::BorshDeserialize;
use borsh::schema::{BorshSchemaContainer, Declaration, Definition};

#[cfg(not(target_arch = "wasm32"))]
pub mod versions;

/// A version of an interface, by the sha256 of its record.
pub type Version = [u8; 32];

pub fn version_of(record: &[u8]) -> Version {
    use sha2::{Digest, Sha256};
    Sha256::digest(record).into()
}

pub fn baseline(schema: &BorshSchemaContainer) -> Result<Vec<u8>, String> {
    let container = BorshSchemaContainer::for_type::<BorshSchemaContainer>();
    let bytes = borsh::to_vec(schema).map_err(|error| error.to_string())?;
    let json = borsh_json::decode(&container, container.declaration(), "interface", &bytes)
        .map_err(|fault| format!("the interface reads as no baseline: {fault}"))?;
    let mut text = serde_json::to_vec_pretty(&in_key_order(json)).map_err(|e| e.to_string())?;
    text.push(b'\n');
    Ok(text)
}

fn in_key_order(value: serde_json::Value) -> serde_json::Value {
    match value {
        serde_json::Value::Object(map) => {
            let mut entries: Vec<(String, serde_json::Value)> = map.into_iter().collect();
            entries.sort_by(|a, b| a.0.cmp(&b.0));
            let sorted = entries
                .into_iter()
                .map(|(key, value)| (key, in_key_order(value)))
                .collect();
            serde_json::Value::Object(sorted)
        }
        serde_json::Value::Array(items) => {
            serde_json::Value::Array(items.into_iter().map(in_key_order).collect())
        }
        other => other,
    }
}

pub fn from_baseline(text: &[u8]) -> Result<BorshSchemaContainer, String> {
    let container = BorshSchemaContainer::for_type::<BorshSchemaContainer>();
    let json: serde_json::Value = serde_json::from_slice(text).map_err(|e| e.to_string())?;
    let bytes = borsh_json::encode(&container, container.declaration(), "baseline", &json)
        .map_err(|fault| format!("the baseline names no interface: {fault}"))?;
    let schema = BorshSchemaContainer::try_from_slice(&bytes).map_err(|error| error.to_string())?;
    schema
        .validate()
        .map_err(|error| format!("the baseline does not hold together: {error:?}"))?;
    let hollow = schema
        .definitions()
        .find(|(name, _)| only_wraps_itself(&schema, name))
        .map(|(name, _)| name.clone());
    match hollow {
        Some(name) => Err(format!(
            "{name} is only lists and options of itself, so it holds no value"
        )),
        None => Ok(schema),
    }
}

fn wrapped<'a>(schema: &'a BorshSchemaContainer, name: &str) -> Option<&'a Declaration> {
    match schema.get_definition(name)? {
        Definition::Sequence { elements, .. } => Some(elements),
        Definition::Enum { variants, .. } => match variants.as_slice() {
            [(_, none, _), (_, some, held)]
                if (none.as_str(), some.as_str()) == ("None", "Some") =>
            {
                Some(held)
            }
            _ => None,
        },
        _ => None,
    }
}

fn only_wraps_itself(schema: &BorshSchemaContainer, name: &str) -> bool {
    let within = std::iter::successors(wrapped(schema, name), |held| wrapped(schema, held));
    let named = schema.definitions().count();
    within.take(named).any(|held| held == name)
}

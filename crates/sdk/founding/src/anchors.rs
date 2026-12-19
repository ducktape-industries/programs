//! crosspond's founding params from founding.toml's epoch length and anchors.toml's links and
//! offers: what a network founded from the bundle joins at once, and what it may join later.
use crosspond::{Anchor, CertificateKind, Founding, Relay};
use toml::{Table, Value};

use crate::Result;

pub const ANCHORS: &str = include_str!("../anchors.toml");

pub fn founding(founding: &str, anchors: &str) -> Result<Founding> {
    let founding: Table = founding.parse()?;
    let epoch_length = match founding.get("epoch_length").and_then(Value::as_integer) {
        Some(blocks) => Some(u64::try_from(blocks)?),
        None => None,
    };
    let anchors: Table = anchors.parse()?;
    let links = list(&anchors, "links")
        .iter()
        .map(anchor)
        .collect::<Result<Vec<Anchor>>>()?;
    let offered = list(&anchors, "offered")
        .iter()
        .map(anchor)
        .collect::<Result<Vec<Anchor>>>()?;
    Ok(Founding {
        epoch_length,
        links,
        offered,
    })
}

fn list<'a>(table: &'a Table, key: &str) -> &'a [Value] {
    table
        .get(key)
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
}

fn text<'a>(table: &'a Table, key: &str) -> Result<&'a str> {
    let named = table.get(key).and_then(Value::as_str);
    Ok(named.ok_or_else(|| format!("an anchor names {key} as text"))?)
}

fn count(table: &Table, key: &str) -> Result<u64> {
    let named = table.get(key).and_then(Value::as_integer);
    let blocks = named.ok_or_else(|| format!("an anchor names {key} as a number"))?;
    Ok(u64::try_from(blocks)?)
}

fn anchor(value: &Value) -> Result<Anchor> {
    let table = value.as_table().ok_or("an anchor is a table")?;
    let network = bytes(text(table, "network")?)?;
    let network: [u8; 32] = network
        .try_into()
        .map_err(|_| "an anchor's network is a 32-byte id")?;
    let validators = list(table, "validators")
        .iter()
        .map(|key| bytes(key.as_str().ok_or("a validator is a hex key")?))
        .collect::<Result<Vec<Vec<u8>>>>()?;
    let relays = list(table, "relays")
        .iter()
        .map(relay)
        .collect::<Result<Vec<Relay>>>()?;
    let ports = list(table, "ports")
        .iter()
        .map(|role| Ok(role.as_str().ok_or("a port is a role's name")?.to_owned()))
        .collect::<Result<Vec<String>>>()?;
    Ok(Anchor {
        network,
        name: text(table, "name")?.to_owned(),
        epoch_length: count(table, "epoch_length")?,
        epoch: count(table, "epoch")?,
        kind: CertificateKind::Ed25519SimplexFinalize,
        validators,
        relays,
        ports,
    })
}

fn relay(value: &Value) -> Result<Relay> {
    let table = value.as_table().ok_or("a relay is a table")?;
    let at = table.get("at").and_then(Value::as_str).unwrap_or_default();
    Ok(Relay {
        key: bytes(text(table, "key")?)?,
        at: at.to_owned(),
    })
}

fn bytes(hex: &str) -> Result<Vec<u8>> {
    let odd = hex.len() % 2 == 1;
    if odd {
        return Err(format!("{hex} is no hex: its length is odd").into());
    }
    (0..hex.len())
        .step_by(2)
        .map(|at| {
            let pair = hex.get(at..at + 2).ok_or("hex is ASCII")?;
            Ok(u8::from_str_radix(pair, 16)?)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANCHORED: &str = r#"
[[links]]
network = "725bcad16a1005eef8efe8db1d84ec5d58d00a6b4fd38d6446e5a3d845f71fb5"
name = "duckpond"
epoch_length = 64
epoch = 3
validators = ["75bf265d1e35103677d009f4fbba0401996c437f56e0481b3a9f9c1e53afe37d"]
ports = ["chat"]

[[links.relays]]
key = "0707070707070707070707070707070707070707070707070707070707070707"
at = "halo.duckpond.example:9100"
"#;

    #[test]
    fn the_bundles_own_anchors_and_epoch_length_make_crossponds_founding() {
        let packed = founding(crate::FOUNDING, ANCHORS).unwrap();
        assert_eq!(packed.epoch_length, Some(64));
        assert!(packed.links.is_empty());
        let [duckpond] = packed.offered.as_slice() else {
            panic!(
                "the bundle offers duckpond alone, not {}",
                packed.offered.len()
            );
        };
        assert_eq!(duckpond.name, "duckpond");
        assert_eq!(duckpond.ports, ["chat", "crosspond/messaging"]);
        assert!(duckpond.relays.is_empty());
        let grants = crate::HALO_GRANTS
            .iter()
            .find(|(program, ..)| *program == crosspond::PROGRAM)
            .unwrap();
        assert!(!grants.1.contains(&crate::Capability::Http));
    }

    #[test]
    fn an_offer_reads_as_an_anchor_and_opens_nothing_at_founding() {
        let offering = ANCHORED
            .replace("[[links]]", "[[offered]]")
            .replace("[[links.relays]]", "[[offered.relays]]");
        let packed = founding("", &offering).unwrap();
        assert!(packed.links.is_empty());
        assert_eq!(packed.offered.len(), 1);
        assert_eq!(packed.offered[0].ports, ["chat"]);
    }

    #[test]
    fn an_anchor_names_the_network_its_trust_its_halos_and_its_ports() {
        let packed = founding("epoch_length = 32", ANCHORED).unwrap();
        assert_eq!(packed.epoch_length, Some(32));
        let [anchor] = packed.links.as_slice() else {
            panic!("one anchor, not {}", packed.links.len());
        };
        assert_eq!(anchor.network[..4], [0x72, 0x5b, 0xca, 0xd1]);
        assert_eq!((anchor.epoch_length, anchor.epoch), (64, 3));
        assert_eq!(anchor.validators[0].len(), 32);
        assert_eq!(anchor.relays[0].key, vec![7; 32]);
        assert_eq!(anchor.relays[0].at, "halo.duckpond.example:9100");
        assert_eq!(anchor.ports, ["chat"]);
        let short = founding("", &ANCHORED.replace("725bcad1", ""));
        assert!(short.is_err());
    }
}

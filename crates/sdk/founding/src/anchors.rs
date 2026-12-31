//! crosspond's founding params from founding.toml's epoch length and the links and offers of the
//! anchors file its publisher names (`make wasm-founding ANCHORS=FILE`): what a network founded
//! from the bundle joins at once, and what it may join later. With no file it is told of nobody.
//! Whoever wants to connect with it later asks, and one of its people says yes or no: a network that
//! has just begun knows nobody yet, and what another copied of it before anyone looked can't be taken
//! back.
use abi::open::Later;
use crosspond::{Anchor, CertificateKind, Founding, Position, Relay};
use toml::{Table, Value};

use crate::Result;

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
        door: Later(Some(Position::Ask)),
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
network = "0a1b2c3d0a1b2c3d0a1b2c3d0a1b2c3d0a1b2c3d0a1b2c3d0a1b2c3d0a1b2c3d"
name = "example"
epoch_length = 64
epoch = 3
validators = ["0505050505050505050505050505050505050505050505050505050505050505"]
ports = ["crosspond/messaging"]

[[links.relays]]
key = "0707070707070707070707070707070707070707070707070707070707070707"
at = "halo.example.org:9100"
"#;

    #[test]
    fn a_pack_built_with_no_anchors_offers_nobody() {
        let packed = founding(crate::FOUNDING, "").unwrap();
        assert_eq!(packed.epoch_length, Some(64));
        assert!(packed.links.is_empty());
        assert!(packed.offered.is_empty());
        assert_eq!(packed.door, Later(Some(Position::Ask)));
        let stated = crate::schema::requires(crosspond::PROGRAM).unwrap();
        let halo = stated.halo.unwrap();
        assert!(!halo.grants.contains(&halo::Capability::Http));
    }

    #[test]
    fn an_offer_reads_as_an_anchor_and_opens_nothing_at_founding() {
        let offering = ANCHORED
            .replace("[[links]]", "[[offered]]")
            .replace("[[links.relays]]", "[[offered.relays]]");
        let packed = founding("", &offering).unwrap();
        assert!(packed.links.is_empty());
        assert_eq!(packed.offered.len(), 1);
        assert_eq!(packed.offered[0].ports, ["crosspond/messaging"]);
    }

    #[test]
    fn an_anchor_names_the_network_its_trust_its_halos_and_its_ports() {
        let packed = founding("epoch_length = 32", ANCHORED).unwrap();
        assert_eq!(packed.epoch_length, Some(32));
        let [anchor] = packed.links.as_slice() else {
            panic!("one anchor, not {}", packed.links.len());
        };
        assert_eq!(anchor.network[..4], [0x0a, 0x1b, 0x2c, 0x3d]);
        assert_eq!((anchor.epoch_length, anchor.epoch), (64, 3));
        assert_eq!(anchor.validators[0].len(), 32);
        assert_eq!(anchor.relays[0].key, vec![7; 32]);
        assert_eq!(anchor.relays[0].at, "halo.example.org:9100");
        assert_eq!(anchor.ports, ["crosspond/messaging"]);
        let short = founding("", &ANCHORED.replacen("0a1b2c3d", "", 1));
        assert!(short.is_err());
    }
}

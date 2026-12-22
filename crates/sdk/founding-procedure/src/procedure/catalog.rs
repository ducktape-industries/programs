//! One registered catalog endpoint assigned to the founding halo, and the team's shared reader.
use egress_contract::{self as egress, Op, PROGRAM};

use super::call::{self, Batch};
use crate::port::{Port, Refused};

const SERVICE: &str = "app-catalog";
const TOOL: &[u8] = include_bytes!("app_catalog.toml");

pub fn tool() -> (String, Vec<u8>) {
    ("/shared/tools/app_catalog.toml".to_owned(), TOOL.to_vec())
}

pub async fn connect(
    port: &impl Port,
    node: &[u8],
    code: abi::BlobId,
    batch: &mut Batch,
) -> Result<(), Refused> {
    let named = egress::ask::Service {
        name: SERVICE.into(),
    };
    let registered = call::asked(port, PROGRAM, named).await?;
    if registered.is_none() {
        let register = Op::Register {
            service: SERVICE.into(),
        };
        batch.add(PROGRAM, &register);
    }
    let nodes = vec![node.to_vec()];
    let assigned = registered.is_some_and(|service| service.nodes == nodes);
    if !assigned {
        let assign = Op::Assign {
            service: SERVICE.into(),
            nodes,
        };
        batch.add(PROGRAM, &assign);
    }
    let endpoint = egress::Endpoint {
        code,
        needs: vec![abi::role::halo::Capability::Submit],
        base: Some(egress::CATALOG_BASE.into()),
    };
    let current = egress::ask::Endpoint {
        service: SERVICE.into(),
    };
    if call::asked(port, PROGRAM, current).await?.as_ref() != Some(&endpoint) {
        let set = Op::Endpoint {
            service: SERVICE.into(),
            endpoint: Some(endpoint),
        };
        batch.add(PROGRAM, &set);
    }
    Ok(())
}

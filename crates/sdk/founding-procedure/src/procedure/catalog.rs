//! One registered catalog endpoint assigned to the founding halo, and the team's shared reader.
use egress_contract::{self as egress, Op, PROGRAM};

use super::{PROGRAMS, call, network};
use crate::port::{Port, Refused};

const SERVICE: &str = "app-catalog";
const TOOL: &[u8] = include_bytes!("app_catalog.toml");

type Tool = (String, Vec<u8>);

pub async fn connect(port: &impl Port, node: &[u8]) -> Result<Option<Tool>, Refused> {
    let asked = programs_contract::ask::Program(PROGRAM.to_owned());
    let (_, entry) = call::asked(port, PROGRAMS, asked).await?;
    let Some(entry) = entry else {
        return Ok(None);
    };
    network::place(port, node, PROGRAM).await?;
    let named = egress::ask::Service {
        name: SERVICE.into(),
    };
    let registered = call::asked(port, PROGRAM, named).await?;
    if registered.is_none() {
        let register = Op::Register {
            service: SERVICE.into(),
        };
        call::send(port, PROGRAM, &register).await?;
    }
    let nodes = vec![node.to_vec()];
    let assigned = registered.is_some_and(|service| service.nodes == nodes);
    if !assigned {
        let assign = Op::Assign {
            service: SERVICE.into(),
            nodes,
        };
        call::send(port, PROGRAM, &assign).await?;
    }
    let endpoint = egress::Endpoint {
        code: entry.code,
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
        call::send(port, PROGRAM, &set).await?;
    }
    let path = "/shared/tools/app_catalog.toml".to_owned();
    Ok(Some((path, TOOL.to_vec())))
}

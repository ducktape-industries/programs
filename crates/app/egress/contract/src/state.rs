//! Everything egress keeps: each registered service with its owner, who serves it and its
//! endpoint, each unregistered name's last owner, and each service's next turn in the election. Which nodes run egress is halo's alone, read as it is asked.
use borsh::{BorshDeserialize, BorshSerialize};
use store::{Kind, Map, Owned};

use crate::{AccountNumber, Endpoint, Request, Servers, ServiceRow};

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Asked {
    pub request: Request,
    pub sender: Option<AccountNumber>,
}

pub struct Service;

impl Kind for Service {
    const KIND: &'static str = "egress.service";
}

pub const SERVICES: Map<String, Owned<ServiceRow, Service>> = Map::new("service/");
pub const RETIRED: Map<String, AccountNumber> = Map::new("retired/");
pub const ELECTED: Map<String, Vec<u8>> = Map::new("elected/");
pub const ENDPOINTS: Map<String, Endpoint> = Map::new("endpoint/");
pub const RESERVED_NODES: Map<String, Vec<Vec<u8>>> = Map::new("reserved-nodes/");
pub const SERVERS: Map<String, Servers> = Map::new("servers/");

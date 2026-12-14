//! The founder's name belongs in identity's genesis alongside the key the device just made.

use abi::founding::{Action, Created, Details};
use identity_contract::{Founder, Founding, Genesis};

use super::call;
use super::pack::FOUNDED;
use crate::port::{Port, Refused};

pub async fn create(port: &impl Port, details: &Details) -> Result<Created, Refused> {
    let key = call::founder_key(port, &details.network).await?;
    let founder = Founder {
        scheme: abi::Scheme::Ed25519,
        key: key.founder.clone(),
    };
    let identity = Genesis {
        founder: Founding::Named {
            founder,
            name: details.name.clone(),
        },
    };
    let params = vec![(
        identity_contract::PROGRAM.to_owned(),
        abi::encode(&identity),
    )];
    let picked = FOUNDED.iter().map(|id| (*id).to_owned()).collect();
    let genesis = call::genesis(port, picked, params).await?;
    Ok(Created {
        key,
        genesis,
        action: Action::Continue,
    })
}

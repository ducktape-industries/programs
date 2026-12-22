use crate::Until;
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UntilArgs {
    Merged,
    Closed,
    Either,
}

impl From<UntilArgs> for Until {
    fn from(until: UntilArgs) -> Until {
        match until {
            UntilArgs::Merged => Until::Merged,
            UntilArgs::Closed => Until::Closed,
            UntilArgs::Either => Until::Either,
        }
    }
}

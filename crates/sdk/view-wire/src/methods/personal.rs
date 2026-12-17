//! What this program's view shares between a person's devices. The host supplies the network,
//! account and program; a declaration carries none of them.
use borsh::{BorshDeserialize, BorshSerialize};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub enum PersonalName {
    Key(String),
    Children(String),
}

#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Serialize,
    Deserialize,
    BorshSerialize,
    BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub enum PersonalType {
    Flag,
    Number,
    Text,
    TextList,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct PersonalField {
    pub name: PersonalName,
    pub value: PersonalType,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub enum PersonalCall {
    Open(Vec<PersonalField>),
    Import(Vec<(String, Vec<u8>)>),
    Edit(Vec<(String, Option<Vec<u8>>)>),
}

impl PersonalField {
    pub fn includes(&self, key: &str) -> bool {
        match &self.name {
            PersonalName::Key(name) => !name.is_empty() && key == name,
            PersonalName::Children(prefix) => {
                let Some(child) = key.strip_prefix(prefix) else {
                    return false;
                };
                !prefix.is_empty() && !child.is_empty() && !child.contains('/')
            }
        }
    }
}

impl PersonalType {
    pub fn accepts(self, value: &[u8]) -> bool {
        match self {
            Self::Flag => borsh::from_slice::<bool>(value).is_ok(),
            Self::Number => borsh::from_slice::<u64>(value).is_ok(),
            Self::Text => borsh::from_slice::<String>(value).is_ok(),
            Self::TextList => borsh::from_slice::<Vec<String>>(value).is_ok(),
        }
    }
}

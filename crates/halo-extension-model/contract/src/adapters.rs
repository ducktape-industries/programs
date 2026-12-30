//! The programs that call AI providers for model, an adapter each: which one a provider's calls go by,
//! and what a person needs to add an account of it. model names no provider itself.
use abi::BlobId;
use abi::open::Later;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use model_adapter_trait::Naming;
use program::ProgramId;

/// The program an owner of the network turns on for a provider, as the code they read: an update of a
/// program held by somebody else than model's holder waits until an owner turns it on as well.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Chosen {
    pub program: ProgramId,
    pub code: BlobId,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Adapter {
    /// The word the provider's accounts, models and prices are kept by. An agent's settings name it by
    /// `program`, or by this word as they did before.
    pub provider: String,
    /// What people call it, where a program that is on says so.
    pub name: Option<String>,
    /// The program its calls go by. None: they go nowhere, for why `off` says.
    pub program: Option<ProgramId>,
    pub off: Option<String>,
    pub ways: Vec<WayIn>,
    /// What people know its models by, like `Claude`.
    pub product: Later<Option<String>>,
    /// How its models are named to people. None: by the names it gives them.
    pub naming: Later<Option<Naming>>,
}

/// A way to have an account of a provider, as `Ways` names it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct WayIn {
    pub id: String,
    /// None: whoever adds the account says where its server answers.
    pub address: Option<String>,
    pub needs: Needs,
}

abi::words! {
    /// What an account of a way holds.
    pub enum Needs {
        Nothing = 0,
        Key = 1,
        SignIn = 2,
    }
}

/// The program that calls a provider, as the code a node runs to ask it, or why none does.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum AdapterOf {
    Runs { program: ProgramId, code: BlobId } = 0,
    Nobody(String) = 1,
}

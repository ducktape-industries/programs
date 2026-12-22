use identity_contract::AccountNumber;
use store::Set;

pub const EXTERNAL: Set<u64> = Set::new("external/");
pub const EXTERNAL_AGENTS: Set<AccountNumber> = Set::new("external-agent/");

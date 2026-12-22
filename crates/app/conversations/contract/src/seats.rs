use crate::AccountNumber;
use crate::state::RootKey;
use ::program::ProgramId;
use store::Set;

pub const SEATS: Set<(ProgramId, AccountNumber, [u8; 32], RootKey)> = Set::new("account-seat/");

use crate::state::RootKey;
use store::Set;

pub const THREAD_LINKS: Set<(RootKey, u64, u64, String)> = Set::new("thread-link/");

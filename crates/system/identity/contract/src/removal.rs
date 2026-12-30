//! What removing one of an account's keys takes, for the program and for the app, whose card says it
//! before the removal is signed.
use crate::{Key, RemovalAgreement};

const MOST_KEYS_AGREEING_TO_REMOVE_A_SENIOR_KEY: usize = 2;

/// `have_a_say` counts the account's guards, or all its keys where it has none.
pub fn agreements_needed_to_remove_a_senior_key(have_a_say: usize) -> usize {
    have_a_say
        .saturating_sub(1)
        .min(MOST_KEYS_AGREEING_TO_REMOVE_A_SENIOR_KEY)
}

/// What pressing Remove on one of an account's keys does, signed by another of its keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Removal {
    /// Nothing: the account's last key, or a signer the account does not hold.
    Kept,
    /// The key goes.
    Now,
    /// The signer's agreement is recorded, the agreed-th of the needed.
    Agrees { agreed: usize, needed: usize },
    /// The signer agreed already; the key goes once needed keys have.
    Agreed { agreed: usize, needed: usize },
}

/// `guards` are those of the account; where it has any, one of them is the `signer`.
pub fn removal(
    keys: &[Key],
    guards: &[Key],
    agreements: &[RemovalAgreement],
    signer: &[u8],
    removed: &Key,
) -> Removal {
    let judging = match guards.is_empty() {
        true => keys,
        false => guards,
    };
    let judges = |key: &[u8]| judging.iter().any(|held| held.key == key);
    let Some(remover) = judging.iter().find(|held| held.key == signer) else {
        return Removal::Kept;
    };
    if keys.len() == 1 {
        return Removal::Kept;
    }
    let removes_a_senior_key = judges(&removed.key) && removed.added_at < remover.added_at;
    if !removes_a_senior_key {
        return Removal::Now;
    }
    let needed = agreements_needed_to_remove_a_senior_key(judging.len());
    let agreeing: Vec<&[u8]> = agreements
        .iter()
        .filter(|agreement| agreement.removed == removed.key && judges(&agreement.agreeing))
        .map(|agreement| agreement.agreeing.as_slice())
        .collect();
    let agreed = agreeing.len();
    let signer_agreed = agreeing.contains(&signer);
    let agreed_after_this_press = agreed + usize::from(!signer_agreed);
    match (agreed_after_this_press >= needed, signer_agreed) {
        (true, _) => Removal::Now,
        (false, true) => Removal::Agreed { agreed, needed },
        (false, false) => Removal::Agrees {
            agreed: agreed_after_this_press,
            needed,
        },
    }
}

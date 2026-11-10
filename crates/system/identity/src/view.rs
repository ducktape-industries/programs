//! What a view shows of an account. Who the reader is comes with the
//! session (`Session.account`); no view asks identity for it.
use std::collections::BTreeMap;
use std::future::Future;

use borsh::{BorshDeserialize, BorshSerialize};

use crate::{Account, AccountNumber, Key, PageRequest, PageResponse, RemovalAgreement, ask};

/// What pressing Remove on one of an account's keys does, signed by another of its keys.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub enum Removal {
    /// Nothing: the account's last key, or a signer the account does not hold.
    #[default]
    Kept,
    /// The key goes.
    Now,
    /// The signer's agreement is recorded, the agreed-th of the needed.
    Agrees { agreed: usize, needed: usize },
    /// The signer agreed already; the key goes once needed keys have.
    Agreed { agreed: usize, needed: usize },
}

pub fn removal(
    keys: &[Key],
    agreements: &[RemovalAgreement],
    signer: &[u8],
    removed: &Key,
) -> Removal {
    let Some(remover) = keys.iter().find(|held| held.key == signer) else {
        return Removal::Kept;
    };
    if keys.len() == 1 {
        return Removal::Kept;
    }
    let removes_a_senior_key = removed.added_at < remover.added_at;
    if !removes_a_senior_key {
        return Removal::Now;
    }
    let needed = crate::agreements_needed_to_remove_a_senior_key(keys.len());
    let agreeing: Vec<&[u8]> = agreements
        .iter()
        .filter(|agreement| agreement.removed == removed.key)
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

// Each account's picture by its number (its card's avatar), over every page
// of identity's accounts; an account with none is left out. `ask` is
// `|ask| host.query(ask)` in a view, so this crate links no view runtime.
pub async fn avatars<F: Future<Output = Result<PageResponse<Account>, ::program::Error>>>(
    ask: impl Fn(ask::List) -> F,
) -> Result<BTreeMap<AccountNumber, ::program::BlobId>, ::program::Error> {
    let mut avatars = BTreeMap::new();
    let mut after = None;
    loop {
        let page = ask(ask::List {
            page: PageRequest {
                after,
                ..PageRequest::every()
            },
        })
        .await?;
        let pictured = page
            .items
            .into_iter()
            .filter_map(|account| Some((account.number, account.card.avatar?)));
        avatars.extend(pictured);
        after = page.next;
        if after.is_none() {
            return Ok(avatars);
        }
    }
}

pub fn listed(kind: &crate::Kind) -> bool {
    match kind {
        crate::Kind::Program { standing, .. } => standing_listed(*standing),
        crate::Kind::User | crate::Kind::System(_) => true,
        crate::Kind::Foreign { .. } => false,
    }
}

pub fn account_listed(account: &Account) -> bool {
    !account.revoked()
}

pub fn standing_listed(standing: crate::Standing) -> bool {
    standing != crate::Standing::Revoked
}

pub fn named(name: &str, kind: &crate::Kind) -> String {
    match design::note(kind) {
        Some(note) => format!("{name} ({note})"),
        None => name.to_owned(),
    }
}

pub fn kind(
    kind: &crate::Kind,
    name_of: impl FnOnce(crate::AccountNumber) -> Option<String>,
) -> String {
    let what = design::runner_badge(kind, |manager| {
        name_of(manager).unwrap_or_else(|| format!("#{manager}"))
    })
    .unwrap_or_else(|| "User".into());
    match design::note(kind) {
        Some(note) => format!("{what} · {note}"),
        None => what,
    }
}

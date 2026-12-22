//! The accounts a view names people by, as identity lists them, and what each link some of them
//! come over is called here: read whole once, then each account a block wrote put in its place.
use crate::view::Names;
use crate::{LinkId, PageRequest, PageResponse};
use ::program::{BlobId, Error};
use identity_contract::{Account, AccountNumber};
use std::collections::{BTreeMap, BTreeSet};
use std::future::Future;

#[derive(Clone, Default, PartialEq)]
pub struct Accounts {
    rows: Vec<Account>,
    links: BTreeMap<LinkId, Option<String>>,
}

impl Accounts {
    pub fn of(rows: Vec<Account>) -> Self {
        Self {
            rows,
            links: BTreeMap::new(),
        }
    }

    /// Every account identity lists. Of `held`, only the names of the links stay known.
    pub async fn read<F, G>(
        accounts: impl Fn(identity_contract::ask::List) -> F,
        link: impl Fn(crosspond_contract::ask::Link) -> G,
        held: Option<Self>,
    ) -> Result<Self, Error>
    where
        F: Future<Output = Result<PageResponse<Account>, Error>>,
        G: Future<Output = Result<Option<crosspond_contract::Link>, Error>>,
    {
        let mut read = Self::default();
        let mut after = None;
        loop {
            let page = accounts(identity_contract::ask::List {
                page: PageRequest {
                    after,
                    ..PageRequest::every()
                },
            })
            .await?;
            read.rows.extend(page.items);
            after = page.next;
            if after.is_none() {
                break;
            }
        }
        let known = held.into_iter().flat_map(|held| held.links);
        read.links = known.filter(|(_, name)| name.is_some()).collect();
        read.linked(link).await
    }

    /// The same accounts, each link they come over named.
    pub async fn linked<G>(
        mut self,
        link: impl Fn(crosspond_contract::ask::Link) -> G,
    ) -> Result<Self, Error>
    where
        G: Future<Output = Result<Option<crosspond_contract::Link>, Error>>,
    {
        let come_over = self.names().links();
        self.links.retain(|link, _| come_over.contains(link));
        for unnamed in self.unnamed() {
            let row = link(crosspond_contract::ask::Link { link: unnamed }).await?;
            self.links.insert(unnamed, row.map(|row| row.name));
        }
        Ok(self)
    }

    /// Puts what identity holds of one account now, and says whether that moved anything.
    pub fn put(&mut self, number: AccountNumber, now: Option<Account>) -> bool {
        let at = self.rows.binary_search_by_key(&number, |row| row.number);
        match (at, now) {
            (Ok(at), Some(now)) => std::mem::replace(&mut self.rows[at], now) != self.rows[at],
            (Ok(at), None) => {
                self.rows.remove(at);
                true
            }
            (Err(at), Some(now)) => {
                self.rows.insert(at, now);
                true
            }
            (Err(_), None) => false,
        }
    }

    pub fn rows(&self) -> &[Account] {
        &self.rows
    }

    /// The links no name was asked for yet.
    pub fn unnamed(&self) -> BTreeSet<LinkId> {
        let mut links = self.names().links();
        links.retain(|link| !self.links.contains_key(link));
        links
    }

    pub fn names(&self) -> Names {
        let links = (self.links.iter())
            .filter_map(|(link, name)| Some((*link, name.clone()?)))
            .collect();
        Names::from_accounts(self.rows.iter().cloned()).with_links(&links)
    }

    pub fn avatars(&self) -> BTreeMap<AccountNumber, BlobId> {
        (self.rows.iter())
            .filter_map(|account| Some((account.number, account.card.avatar?)))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn account(number: AccountNumber, name: &str) -> Account {
        Account {
            number,
            card: identity::Card {
                name: name.into(),
                avatar: None,
                bio: None,
                updated_at: 0,
            },
            control: identity::Control::User { keys: Vec::new() },
        }
    }

    #[test]
    fn an_account_put_takes_its_place_and_says_whether_it_moved() {
        let mut held = Accounts::of(vec![account(2, "ada"), account(7, "eddy")]);
        assert!(!held.put(2, Some(account(2, "ada"))));
        assert!(held.put(2, Some(account(2, "ada lovelace"))));
        assert!(held.put(5, Some(account(5, "grace"))));
        assert!(held.put(7, None));
        assert!(!held.put(7, None));
        let named: Vec<&str> = (held.rows().iter())
            .map(|account| account.card.name.as_str())
            .collect();
        assert_eq!(named, ["ada lovelace", "grace"]);
    }
}

//! A company folder's search on its node over the lane `files/search`: the asker's words sealed to
//! the node device's agreement key and signed by the asker's key, and the hits sealed back to the
//! asker's, each bound to its direction, the folder and the asker; a page at a time.
use borsh::{BorshDeserialize, BorshSerialize};
use error::Error;
use seal::{BodyContext, WrapContext};

use crate::fault;
use crate::index::Hit;

pub use files_contract::SEARCH_LANE as LANE;
pub const PURPOSE: &str = "files-search/v1";
pub const QUERY: &str = "files-search/query/v1";
pub const HITS: &str = "files-search/hits/v1";

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Sealed {
    pub wrapped: Vec<u8>,
    pub nonce: [u8; 24],
    pub body: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Request {
    pub folder: String,
    pub to: [u8; 32],
    pub query: Sealed,
    pub key: Vec<u8>,
    pub signature: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub enum Answer {
    Hits(Sealed),
    Failed(String),
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Asking {
    pub text: String,
    pub after: Option<Vec<String>>,
    pub limit: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Found {
    pub hits: Vec<Hit>,
    pub next: Option<Vec<String>>,
}

pub fn signed(node: &[u8], folder: &str, to: &[u8; 32], query: &Sealed) -> Result<Vec<u8>, Error> {
    borsh::to_vec(&(node, folder, to, query)).map_err(fault)
}

fn random<const N: usize>() -> Result<[u8; N], Error> {
    mls_member::random::bytes::<N>().ok_or_else(|| fault("no randomness seeded"))
}

fn unsealed(refusal: seal::Refused) -> Error {
    fault(format!("a search's seal: {refusal:?}"))
}

fn body<'a>(label: &'a str, folder: &'a str, asker: u64) -> BodyContext<'a> {
    BodyContext {
        channel_id: folder,
        message_id: label,
        epoch: 0,
        author: asker,
    }
}

pub fn sealed<T: BorshSerialize>(
    to: &[u8; 32],
    label: &str,
    folder: &str,
    asker: u64,
    value: &T,
) -> Result<Sealed, Error> {
    let key = random::<32>()?;
    let nonce = random::<24>()?;
    let wrap = WrapContext {
        channel_id: label,
        epoch: asker,
    };
    let wrapped = seal::wrap(to, &key, &wrap, &random::<32>()?).map_err(unsealed)?;
    let plain = borsh::to_vec(value).map_err(fault)?;
    let body = seal::seal_body(&key, &nonce, &body(label, folder, asker), &plain);
    Ok(Sealed {
        wrapped,
        nonce,
        body: body.map_err(unsealed)?,
    })
}

pub fn opened<T: BorshDeserialize>(
    secret: &[u8; 32],
    label: &str,
    folder: &str,
    asker: u64,
    sealed: &Sealed,
) -> Result<T, Error> {
    let wrap = WrapContext {
        channel_id: label,
        epoch: asker,
    };
    let key = seal::unwrap(secret, &sealed.wrapped, &wrap).map_err(unsealed)?;
    let at = body(label, folder, asker);
    let plain = seal::open_body(&key, &sealed.nonce, &at, &sealed.body).map_err(unsealed)?;
    borsh::from_slice(&plain).map_err(fault)
}

pub fn page(hits: Vec<Hit>, after: Option<&[String]>, limit: u32) -> Found {
    let limit = limit.max(1) as usize;
    let mut left = hits
        .into_iter()
        .filter(|hit| after.is_none_or(|after| hit.names.as_slice() > after));
    let hits: Vec<Hit> = left.by_ref().take(limit).collect();
    let more = left.next().is_some();
    let next = more
        .then(|| hits.last().map(|hit| hit.names.clone()))
        .flatten();
    Found { hits, next }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hit(names: &[&str]) -> Hit {
        Hit {
            names: names.iter().map(|name| (*name).to_owned()).collect(),
            dir: false,
            text: true,
            said: None,
        }
    }

    #[test]
    fn a_search_sealed_to_a_device_opens_with_its_secret_for_its_folder_asker_and_way_alone() {
        if !mls_member::random::seeded() {
            mls_member::random::seed([3; 32]);
        }
        let secret = [9u8; 32];
        let public = seal::device_public(&secret);
        let asking = Asking {
            text: "plan".into(),
            after: None,
            limit: 20,
        };
        let sealed = sealed(&public, QUERY, "/c/board", 2, &asking).unwrap();
        let read = opened::<Asking>(&secret, QUERY, "/c/board", 2, &sealed).unwrap();
        assert_eq!(read, asking);
        assert!(opened::<Asking>(&secret, QUERY, "/c/other", 2, &sealed).is_err());
        assert!(opened::<Asking>(&secret, QUERY, "/c/board", 3, &sealed).is_err());
        assert!(opened::<Asking>(&secret, HITS, "/c/board", 2, &sealed).is_err());
        assert!(opened::<Asking>(&[8; 32], QUERY, "/c/board", 2, &sealed).is_err());
    }

    #[test]
    fn what_a_request_signs_names_its_node_folder_reply_key_and_query() {
        let query = Sealed {
            wrapped: vec![1],
            nonce: [2; 24],
            body: vec![3],
        };
        let other = Sealed {
            body: vec![4],
            ..query.clone()
        };
        let signs = signed(b"node", "/c/board", &[5; 32], &query).unwrap();
        assert_ne!(
            signs,
            signed(b"edon", "/c/board", &[5; 32], &query).unwrap()
        );
        assert_ne!(
            signs,
            signed(b"node", "/c/other", &[5; 32], &query).unwrap()
        );
        assert_ne!(
            signs,
            signed(b"node", "/c/board", &[6; 32], &query).unwrap()
        );
        assert_ne!(
            signs,
            signed(b"node", "/c/board", &[5; 32], &other).unwrap()
        );
    }

    #[test]
    fn a_page_of_hits_resumes_after_the_names_the_last_one_ended_on() {
        let hits = vec![hit(&["a"]), hit(&["b"]), hit(&["b", "c"]), hit(&["d"])];
        let first = page(hits.clone(), None, 2);
        assert_eq!(first.hits, hits[..2]);
        assert_eq!(first.next, Some(vec!["b".to_owned()]));
        let second = page(hits.clone(), first.next.as_deref(), 2);
        assert_eq!(second.hits, hits[2..]);
        assert_eq!(second.next, None);
    }
}

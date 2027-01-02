//! One policy read for its page: the policy, what the accounts and teams it names are called, and the items it governs,
//! its own and those of every policy switched into it, a page at a time.
use std::rc::Rc;

use futures::future::try_join_all;
use futures::try_join;
use ownership_contract::{Linked, PageRequest, Party, Policy, PolicyId, ask};
use policy_view::facts::parties;
use policy_view::{named, policy_name};
use view::Paged;
use view::accounts::Names;
use view::design::program_name;
use view::host;
use view::prelude::*;

use crate::called::{called, way};
use crate::kinds::Kind;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Read {
    pub(crate) policy: Option<Policy>,
    pub(crate) names: Names,
    /// The policies whose items it governs: itself and each one switched into it, none once it is switched away.
    sources: Vec<PolicyId>,
}

/// An item the policy governs.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Under {
    /// The policy ownership links it to
    pub(crate) through: PolicyId,
    pub(crate) linked: Linked,
    /// Its kind, where its program states one
    pub(crate) kind: Option<Kind>,
    pub(crate) said: String,
    /// The way under its program that opens it, where one does
    pub(crate) way: Option<Vec<String>>,
}

impl Under {
    pub(crate) fn link(&self, chain: &str) -> Option<String> {
        let way: Vec<&str> = self.way.as_ref()?.iter().map(String::as_str).collect();
        ducklink::mint(chain, &self.linked.program, &way)
    }

    /// Its kind, or its program where it is called by its kind or is of none, and the policy it came through.
    pub(crate) fn hint(&self, shown: PolicyId) -> String {
        let kind = self.kind.as_ref().map(Kind::called);
        let kept = match kind.filter(|kind| *kind != self.said) {
            Some(kind) => kind.to_owned(),
            None => program_name(&self.linked.program).to_string(),
        };
        match self.through == shown {
            true => kept,
            false => say!(kept_from_through, kept, through = self.through),
        }
    }
}

pub(crate) struct OpenPolicy {
    pub(crate) id: PolicyId,
    pub(crate) read: Reread<Read>,
    pub(crate) items: Option<Paged<Under, OpenPolicy>>,
    listed: Vec<PolicyId>,
}

impl OpenPolicy {
    pub(crate) fn open(id: PolicyId, cx: &mut App) -> Entity<Self> {
        cx.new(|cx| {
            let mut open = Self {
                id,
                read: Reread::default(),
                items: None,
                listed: Vec::new(),
            };
            open.reread(cx);
            open
        })
    }

    pub(crate) fn title(&self, reader: Option<&Party>) -> Option<String> {
        let policy = self.read.ready()?.policy.as_ref()?;
        Some(policy_name(policy, reader))
    }

    pub(crate) fn reread(&mut self, cx: &mut Context<Self>) {
        let id = self.id;
        cx.reread_then(
            self,
            |open| &mut open.read,
            |_, reading| read(reading.host(), id),
            Self::reread,
            Self::list_items,
        );
    }

    pub(crate) fn reread_items(&mut self, cx: &mut Context<Self>) {
        if let Some(items) = &mut self.items {
            items.reread(cx);
        }
    }

    fn list_items(&mut self, cx: &mut Context<Self>) {
        let Some(read) = self.read.ready() else {
            return;
        };
        let is_listed = self.items.is_some() & (self.listed == read.sources);
        if is_listed {
            return;
        }
        let sources: Rc<[PolicyId]> = read.sources.clone().into();
        self.listed = read.sources.clone();
        let owner = read.policy.as_ref().map(|policy| policy.owner.clone());
        let ask = move |reading: &Reading, after| {
            under(reading.host(), owner.clone(), sources.clone(), after)
        };
        self.items = Some(Paged::new(ask, |open: &mut Self| open.items.as_mut(), cx));
    }
}

async fn read(host: Host, id: PolicyId) -> Result<Read, host::Error> {
    let policy = host.query(ask::Policy { id }).await?;
    let named = named(&host, policy.iter().flat_map(parties));
    let sources = async {
        match &policy {
            Some(policy) => sources(&host, policy).await,
            None => Ok(Vec::new()),
        }
    };
    let (names, sources) = try_join!(named, sources)?;
    Ok(Read {
        policy,
        names,
        sources,
    })
}

async fn sources(host: &Host, policy: &Policy) -> Result<Vec<PolicyId>, host::Error> {
    if policy.switched_to.is_some() {
        return Ok(Vec::new());
    }
    let mut sources = vec![policy.id];
    let mut asked = 0;
    while asked < sources.len() {
        let switched = sources[asked..]
            .iter()
            .map(|&into| host.query_all(move |page| ask::SwitchedInto { policy: into, page }));
        let switched = try_join_all(switched).await?;
        asked = sources.len();
        sources.extend(switched.into_iter().flatten());
    }
    Ok(sources)
}

/// Where a page of the items ends: which of the sources, and ownership's own cursor in it.
pub(crate) fn cursor(source: u64, inner: &[u8]) -> Vec<u8> {
    let mut bytes = source.to_be_bytes().to_vec();
    bytes.extend_from_slice(inner);
    bytes
}

pub(crate) fn split(cursor: &[u8]) -> (u64, Option<Vec<u8>>) {
    let (head, inner) = cursor.split_at(cursor.len().min(8));
    let source = <[u8; 8]>::try_from(head).map_or(0, u64::from_be_bytes);
    (source, (!inner.is_empty()).then(|| inner.to_vec()))
}

async fn under(
    host: Host,
    owner: Option<Party>,
    sources: Rc<[PolicyId]>,
    after: Option<Vec<u8>>,
) -> Result<host::Page<Under>, host::Error> {
    let (mut source, mut inner) = after.as_deref().map_or((0, None), split);
    loop {
        let at = usize::try_from(source).unwrap_or(usize::MAX);
        let Some(&policy) = sources.get(at) else {
            return Ok((Vec::new(), None));
        };
        let page = PageRequest {
            after: inner.take(),
            limit: None,
        };
        let page = host.query(ask::Linked { policy, page }).await?;
        let called = called(&host, owner.clone(), &page.items).await?;
        let items = page.items.into_iter().zip(&called.said);
        let rows: Vec<Under> = items
            .map(|(linked, said)| Under {
                through: policy,
                kind: called.kind(&linked),
                said: called.label(&linked, said),
                way: way(said),
                linked,
            })
            .collect();
        let is_last = at + 1 >= sources.len();
        let next = match (page.next, is_last) {
            (Some(next), _) => Some(cursor(source, &next)),
            (None, false) => Some(cursor(source + 1, &[])),
            (None, true) => None,
        };
        let found = !rows.is_empty();
        match next {
            Some(next) if !found => (source, inner) = split(&next),
            next => return Ok((rows, next)),
        }
    }
}

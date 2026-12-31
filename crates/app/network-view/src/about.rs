//! Facts that belong to other programs. Each question stands alone so an older or missing
//! program cannot hold up the page, or turn a missing answer into a zero.
use identity_role::{Sort, Which};
use profile_trait::{BlobId, LOGO, Value};
use view::methods::{HostPages, Place, WatchHostPages, refusal};
use view::prelude::*;

use crate::Operations;

#[derive(Default)]
pub struct About {
    pub introduction: Reread<Option<Introduction>>,
    pub members: Reread<Option<Members>>,
}

#[derive(Default)]
pub struct Device {
    pub networks: bool,
    pub add: bool,
    pub share: bool,
}

#[derive(PartialEq)]
pub struct Members {
    pub people: u64,
    pub agents: u64,
}

#[derive(PartialEq)]
pub struct Introduction {
    pub logo: Option<[u8; 32]>,
    pub bio: String,
}

async fn introduction(host: Host) -> Result<Option<Introduction>, Error> {
    if host.seated(profile_trait::NAME).await?.is_none() {
        return Ok(None);
    }
    let names = vec![LOGO.into(), "bio".into()];
    let entries = host.query(profile_trait::ask::Entries { names }).await?;
    let mut entries = entries.into_iter();
    let logo = match entries.next().flatten() {
        Some(Value::Blob {
            id: BlobId::Sha256(id),
            media,
        }) if media.starts_with("image/") => Some(id),
        _ => None,
    };
    let bio = match entries.next().flatten() {
        Some(Value::Text(words)) => words,
        _ => String::new(),
    };
    Ok(Some(Introduction { logo, bio }))
}

async fn members(host: Host) -> Result<Option<Members>, Error> {
    let count = |sort| {
        host.query_where_known(identity_role::ask::Find {
            which: Which::Of(sort),
            page: identity_role::PageRequest::first(1),
        })
    };
    let (people, agents) = futures::try_join!(count(Sort::Person), count(Sort::Agent))?;
    let totals = people
        .and_then(|page| page.all)
        .zip(agents.and_then(|page| page.all));
    Ok(totals.map(|(people, agents)| Members { people, agents }))
}

impl Operations {
    pub(super) fn ask_device(cx: &mut Context<Self>) {
        cx.follow::<WatchHostPages>((), |view, pages, cx| match pages {
            Ok(HostPages { pages }) => {
                view.device.networks = pages.iter().any(|page| page.key == "networks");
                cx.notify();
            }
            Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => {}
            Err(refused) => cx.log_refused("the app's own pages", &refused),
        })
        .detach();
        let hosted = cx.host().hosted();
        cx.hear(hosted, |view, hosted, cx| {
            view.device.add = hosted
                .as_ref()
                .is_some_and(|hosted| hosted.level >= Place::ADD_DEVICE_SINCE_LEVEL);
            view.device.share = hosted.is_some_and(|hosted| hosted.has(ShareText::KIND));
            cx.notify();
        })
        .detach();
    }

    pub(super) fn read_about(&mut self, cx: &mut Context<Self>) {
        self.read_introduction(cx);
        self.read_members(cx);
    }

    fn read_introduction(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.about.introduction,
            |_, read| introduction(read.host()),
            Self::read_introduction,
        );
    }

    fn read_members(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.about.members,
            |_, read| members(read.host()),
            Self::read_members,
        );
    }
}

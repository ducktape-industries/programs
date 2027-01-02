//! The switch for the code of one network, where the app opened the link to it. What it offers is
//! forge-sync's answer for that link.
use ::program::preview::LinkAction;
use abi::NetworkId;
use crosspond_contract::offered::{Offered, Stands};
use ducklink::on_chain;
use forge_sync_contract::{CODE, Copied, Copying, Op, ROLE, ask};
use setting_view::ui::On;
use switch_card::{Known, Switch, Turns, card, known, state, vote};
use validators_role::Motion;
use view::Div;
use view::prelude::*;

use crate::CopiedCode;

/// What is read of it. None of it where the link names a network that nothing here knows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Code {
    network: NetworkId,
    repo: String,
    known: Known,
    copied: Option<Copied>,
    offers: Vec<LinkAction>,
}

/// The path of the link to a switch, where `route` is one.
pub fn path_of(route: &str) -> Option<Vec<String>> {
    let path = ducklink::tail(route.trim_matches('/')).ok()?;
    let is_one = path.first().is_some_and(|kind| kind == CODE);
    is_one.then_some(path)
}

pub async fn read(
    host: Host,
    path: Vec<String>,
    reader: Option<u64>,
) -> Result<Option<Code>, Error> {
    let host = &host;
    let [_, offered @ .., repo] = path.as_slice() else {
        return Ok(None);
    };
    let Some(Offered { network, .. }) = Offered::read(offered) else {
        return Ok(None);
    };
    let repo = repo.clone();
    let copied = ask::Copied {
        network,
        repo: repo.clone(),
    };
    let offers = async {
        match reader {
            Some(reader) => host.query(ask::LinkActions { path, reader }).await,
            None => Ok(Vec::new()),
        }
    };
    let (known, copied, offers) =
        futures::try_join!(known(host, network), host.query(copied), offers)?;
    Ok(known.map(|known| Code {
        network,
        repo,
        known,
        copied,
        offers,
    }))
}

impl Code {
    /// How the two networks stand, where no copying says it better.
    fn stands(&self) -> Stands {
        match self.copied.as_ref().map(|copied| &copied.stands) {
            None | Some(Copying::Shut) => Stands::Off,
            Some(Copying::LinkClosed) => Stands::Ended,
            Some(Copying::Connecting) => match &self.known.why {
                Some(why) => Stands::Failed(why.clone()),
                None => Stands::Connecting,
            },
            Some(Copying::Syncing | Copying::InStep | Copying::Failed { .. }) => Stands::On,
        }
    }

    fn says(&self) -> (String, Option<String>) {
        let network = self.known.name.as_str();
        match self.copied.as_ref().map(|copied| &copied.stands) {
            Some(Copying::Syncing) => (
                say!(copying_it_to_forge).to_owned(),
                Some(say!(it_can_take_some_minutes).to_owned()),
            ),
            Some(Copying::Failed { why }) => (say!(could_not_copy_it, why), None),
            Some(Copying::InStep) => (
                state(&self.stands(), network),
                Some(say!(it_stands_as_last_copied).to_owned()),
            ),
            None | Some(Copying::LinkClosed | Copying::Shut) => (
                state(&self.stands(), network),
                Some(say!(turned_on_it_is_copied, network)),
            ),
            Some(Copying::Connecting) => (state(&self.stands(), network), None),
        }
    }

    /// What a motion makes of it, by the part that decides it.
    fn turns(&self, motion: &Motion) -> Option<Turns> {
        let Motion::Role { role, op } = motion else {
            return None;
        };
        let op = abi::decode::<Op>(op).ok().filter(|_| role == ROLE)?;
        let (turns, network, repo) = match op {
            Op::Copy { network, repo, .. } => (Turns::On, network, repo),
            Op::EndCopy { network, repo } => (Turns::Off, network, repo),
            _ => return None,
        };
        ((network, &repo) == (self.network, &self.repo)).then_some(turns)
    }
}

pub fn drawn(code: &Code, on: On, cx: &mut Context<CopiedCode>) -> Div {
    let (state, means) = code.says();
    let page = code.copied.as_ref().and_then(|copied| copied.page.as_ref());
    let page = page.and_then(|page| on_chain(&on.setting.chain, page));
    let switch = Switch {
        title: say!(code_from_network, network = code.known.name),
        state,
        means,
        offers: &code.offers,
        vote: vote(on, |motion| code.turns(motion)),
        opens: page.map(|link| (say!(open_the_code), link)),
    };
    card(on, switch, cx)
}

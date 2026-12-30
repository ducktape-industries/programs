//! One account's page: the account whole with the valset seat of its keys, the agents it manages,
//! the policies it owns, its status and what it signed lately. It holds its own reads, and rests
//! while another page is shown.
use futures::future::try_join_all;
use identity_contract::{Account, AccountNumber, Face, Sort};
use ownership_contract::Party;
use programs_contract::PageRequest;
use view::prelude::*;
use view::{Paged, Reading};

use crate::activity::{self, Recent};
use crate::owned::Policies;
use crate::status::Draft;
use crate::{Members, words};

#[derive(PartialEq)]
pub(crate) struct Row {
    face: Face,
    pub(crate) bio: Option<String>,
    pub(crate) devices: Vec<Device>,
    pub(crate) seat: Option<valset_contract::Role>,
    pub(crate) harnessed: bool,
}

impl std::ops::Deref for Row {
    type Target = Face;

    fn deref(&self) -> &Face {
        &self.face
    }
}

#[derive(PartialEq)]
pub(crate) struct Device {
    label: Option<String>,
    key: Vec<u8>,
    pub(crate) added_at: u64,
}

impl Device {
    pub(crate) fn title(&self, index: usize) -> String {
        self.label.clone().unwrap_or_else(|| words::device(index))
    }

    pub(crate) fn hex(&self) -> String {
        self.key.iter().map(|byte| format!("{byte:02x}")).collect()
    }
}

pub(crate) struct Member {
    pub(crate) number: u64,
    pub(crate) account: Reread<Option<Row>>,
    pub(crate) managed: Paged<Face, Member>,
    pub(crate) policies: Entity<Policies>,
    pub(crate) status: Reread<Option<identity_contract::Status>>,
    pub(crate) draft: Option<Draft>,
    pub(crate) results: view::design::Results,
    pub(crate) activity: Reread<Recent>,
    // the keys `activity` was read for: it is read again once the account holds others
    signs: Option<Vec<Vec<u8>>>,
    is_shown: bool,
}

/// How the account of a page stands.
pub(crate) enum Stand<'a> {
    Coming,
    Refused(&'a Error),
    Nobody,
    Is(&'a Row),
}

fn is_an_agent(account: &Account) -> bool {
    !account.revoked() & (Sort::of(&account.kind()) == Sort::Agent)
}

fn managed(by: u64, cx: &mut Context<Member>) -> Paged<Face, Member> {
    let ask = move |reading: &Reading, after| {
        let host = reading.host();
        async move {
            let mut after = after;
            loop {
                let managed = identity_contract::ask::Managed {
                    by,
                    page: PageRequest { after, limit: None },
                };
                let page = host.query(managed).await?;
                let agents = page.items.iter().filter(|account| is_an_agent(account));
                let numbers: Vec<AccountNumber> = agents.map(|account| account.number).collect();
                if !numbers.is_empty() {
                    return Ok((shown(&host, numbers).await?, page.next));
                }
                after = page.next;
                if after.is_none() {
                    return Ok((Vec::new(), None));
                }
            }
        }
    };
    Paged::new(ask, managed_slot, cx)
}

pub(crate) fn is_read<T>(asked: &Loadable<T>) -> bool {
    !matches!(asked, Loadable::Idle | Loadable::Loading(_))
}

pub(crate) fn managed_slot(member: &mut Member) -> Option<&mut Paged<Face, Member>> {
    Some(&mut member.managed)
}

impl Member {
    pub(crate) fn open(number: u64, cx: &mut Context<Self>) -> Self {
        let mut member = Self {
            number,
            account: Reread::default(),
            managed: managed(number, cx),
            policies: Policies::of(Party::Account(number), cx),
            status: Reread::default(),
            draft: None,
            results: Default::default(),
            activity: Reread::default(),
            signs: None,
            is_shown: true,
        };
        member.read_account(cx);
        member.read_status(cx);
        member
    }

    pub(crate) fn ask(&mut self, cx: &mut Context<Self>) {
        self.is_shown = true;
        self.read_account(cx);
        self.managed.reread(cx);
        self.policies.update(cx, Policies::ask);
        self.read_status(cx);
        self.read_activity(cx);
    }

    pub(crate) fn rest(&mut self, cx: &mut Context<Self>) {
        let was_shown = std::mem::take(&mut self.is_shown);
        if !was_shown {
            return;
        }
        self.account.rest();
        self.managed.rest();
        self.policies.update(cx, |policies, _| policies.rest());
        self.status.rest();
        self.activity.rest();
        self.leave_draft();
    }

    pub(crate) fn row(&self) -> Option<&Row> {
        self.account.ready()?.as_ref()
    }

    pub(crate) fn stand(&self) -> Stand<'_> {
        match &*self.account {
            Loadable::Idle | Loadable::Loading(_) => Stand::Coming,
            Loadable::Failed(refusal) => Stand::Refused(refusal),
            Loadable::Ready(row) | Loadable::Reloading(row, _) => {
                row.as_ref().map_or(Stand::Nobody, Stand::Is)
            }
        }
    }

    pub(crate) fn has_what_it_opens_with(&self) -> bool {
        match self.stand() {
            Stand::Coming => false,
            Stand::Refused(_) | Stand::Nobody => true,
            Stand::Is(_) => {
                let lists_are_read = !self.managed.is_loading() & self.policies.get().is_read();
                is_read(&self.status) & lists_are_read
            }
        }
    }

    fn keys(&self) -> Option<Vec<Vec<u8>>> {
        let devices = self.row()?.devices.iter();
        Some(devices.map(|device| device.key.clone()).collect())
    }

    fn read_account(&mut self, cx: &mut Context<Self>) {
        let number = self.number;
        cx.reread_then(
            self,
            |member| &mut member.account,
            move |_, reading| account(reading.host(), number),
            Self::read_account,
            |member, cx| {
                let is_behind = member.activity.is_idle() || member.signs != member.keys();
                if member.is_shown && is_behind {
                    member.read_activity(cx);
                }
            },
        );
    }

    // An account that holds no key signs nothing, so nothing is asked of it.
    pub(crate) fn read_activity(&mut self, cx: &mut Context<Self>) {
        self.signs = self.keys();
        if self.signs.as_ref().is_none_or(Vec::is_empty) {
            if !self.activity.is_idle() {
                self.activity = Reread::default();
                cx.notify();
            }
            return;
        }
        let held = self.activity.ready();
        let held = held.map(|recent| recent.items.clone()).unwrap_or_default();
        let read = activity::recent(cx.host(), self.number, held);
        cx.reread_then(
            self,
            |member| &mut member.activity,
            move |_, _| read,
            Self::read_activity,
            |member, cx| {
                let shown = member.activity.ready();
                if let Some(refusal) = member.activity.refused().filter(|_| shown.is_some()) {
                    let name = <Members as View>::NAME;
                    cx.host()
                        .log(format!("{name}: the recent activity refused: {refusal}"));
                }
            },
        );
    }
}

/// Each of `accounts` as every screen shows it: with the picture the network lends it where its own
/// record has none.
async fn shown(host: &Host, accounts: Vec<AccountNumber>) -> Result<Vec<Face>, Error> {
    let faces = host
        .query(identity_contract::ask::Faces { accounts })
        .await?;
    let faces = faces.iter().flatten();
    Ok(faces.filter_map(|face| face.read()).collect())
}

async fn account(host: Host, number: u64) -> Result<Option<Row>, Error> {
    let account = host.query(identity_contract::ask::Get { number });
    let (account, faces) = futures::try_join!(account, shown(&host, vec![number]))?;
    let account = account.filter(|account| !account.revoked());
    let Some((account, face)) = account.zip(faces.into_iter().next()) else {
        return Ok(None);
    };
    let seats = account.keys().iter().map(|key| {
        let key = key.key.clone();
        host.query(valset_contract::ask::Membership { key })
    });
    let mut seats = try_join_all(seats).await?.into_iter().flatten();
    let seat = seats.next().map(|member| member.role);
    let harnessed = match account.kind() {
        identity_contract::Kind::Program {
            script: Some(script),
            ..
        } => {
            let mut names = view::renamed::Names::default();
            match host.seated(agents_trait::NAME).await? {
                Some(runs_agents) => names.same(&host, &script.calls, &runs_agents).await?,
                None => false,
            }
        }
        _ => false,
    };
    let device = |key: &identity_contract::Key| Device {
        label: key.label.clone(),
        key: key.key.clone(),
        added_at: key.added_at,
    };
    Ok(Some(Row {
        bio: account.card.bio.clone(),
        devices: account.keys().iter().map(device).collect(),
        face,
        seat,
        harnessed,
    }))
}

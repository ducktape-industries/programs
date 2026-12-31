//! One account's page: the account whole with the seat of its keys among the validators, the agents it manages,
//! the policies it owns, its status and what it signed lately. It holds its own reads, and rests
//! while another page is shown.
use identity_contract::{RemovalAgreement, agreements_needed_to_remove_a_senior_key};
use identity_role::{
    Account, AccountNumber, Key, Known, Nature, Reference, Which, ask, is_a_passkey,
};
use ownership_role::Party;
use program::abi::open::Open;
use store::PageRequest;
use validators_role::WhichComputers;
use view::prelude::*;
use view::{Paged, Reading};

use crate::activity::{self, Recent};
use crate::owned::Policies;
use crate::status::Draft;
use crate::{Members, words};

#[derive(PartialEq)]
pub(crate) struct Row {
    face: Known,
    pub(crate) devices: Vec<Device>,
    pub(crate) seat: Option<validators_role::Role>,
    pub(crate) harnessed: bool,
}

impl std::ops::Deref for Row {
    type Target = Known;

    fn deref(&self) -> &Known {
        &self.face
    }
}

#[derive(PartialEq)]
pub(crate) struct Device {
    label: Option<String>,
    key: Vec<u8>,
    pub(crate) added_at: u64,
    pub(crate) leaving: Option<Leaving>,
}

/// How many of an account's keys have asked that one goes, of how many it takes: a key taken off by
/// one that came later waits for another.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Leaving {
    pub(crate) agreed: usize,
    pub(crate) needed: usize,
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
    pub(crate) managed: Paged<Known, Member>,
    pub(crate) policies: Entity<Policies>,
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

/// Whether a read answered, or was refused.
pub(crate) fn is_read<T>(asked: &Loadable<T>) -> bool {
    !matches!(asked, Loadable::Idle | Loadable::Loading(_))
}

fn is_an_agent(known: &Known) -> bool {
    !known.revoked() & matches!(known.nature(), Some(Nature::Agent { .. }))
}

fn managed(by: u64, cx: &mut Context<Member>) -> Paged<Known, Member> {
    let ask = move |reading: &Reading, after| {
        let host = reading.host();
        async move {
            let mut after = after;
            loop {
                let managed = ask::Find {
                    which: Which::ManagedBy(by),
                    page: PageRequest { after, limit: None },
                };
                let page = host.query(managed).await?.accounts;
                let managed = page.items.iter().filter_map(Open::read);
                let agents: Vec<Known> = managed.filter(is_an_agent).collect();
                if !agents.is_empty() {
                    return Ok((agents, page.next));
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

pub(crate) fn managed_slot(member: &mut Member) -> Option<&mut Paged<Known, Member>> {
    Some(&mut member.managed)
}

impl Member {
    pub(crate) fn open(number: u64, cx: &mut Context<Self>) -> Self {
        let mut member = Self {
            number,
            account: Reread::default(),
            managed: managed(number, cx),
            policies: Policies::of(Party::Account(number), cx),
            draft: None,
            results: Default::default(),
            activity: Reread::default(),
            signs: None,
            is_shown: true,
        };
        member.read_account(cx);
        member
    }

    pub(crate) fn ask(&mut self, cx: &mut Context<Self>) {
        self.is_shown = true;
        self.read_account(cx);
        self.managed.reread(cx);
        self.policies.update(cx, Policies::ask);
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
        self.activity.rest();
        self.leave_draft();
    }

    pub(crate) fn row(&self) -> Option<&Row> {
        self.account.ready()?.as_ref()
    }

    /// Shows the account as it is read to be now, without waiting for the page to be read again.
    pub(crate) fn is_now(&mut self, known: Option<Known>) {
        if let Some((Some(row), known)) = self.account.ready_mut().zip(known) {
            row.face = known;
        }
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
            Stand::Is(_) => !self.managed.is_loading() & self.policies.get().is_read(),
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
        let number = self.number;
        cx.reread_then(
            self,
            |member| &mut member.activity,
            move |_, reading| activity::recent(reading.host(), number, held),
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

/// All that is known of one account, with the picture the network lends it where its own record has
/// none.
pub(crate) async fn who(host: &Host, number: AccountNumber) -> Result<Option<Known>, Error> {
    let are = vec![Reference::Account(number)];
    let found = host.query(ask::Who { are }).await?;
    Ok(found.iter().flatten().find_map(Open::read))
}

/// The removals of its keys that an account has begun, and how many of its keys each takes.
#[derive(Default)]
struct Begun {
    agreed: Vec<RemovalAgreement>,
    needed: usize,
}

impl Begun {
    fn leaving(&self, key: &[u8]) -> Option<Leaving> {
        let agreed = self.agreed.iter().filter(|removal| removal.removed == key);
        let (agreed, needed) = (agreed.count(), self.needed);
        (agreed > 0).then_some(Leaving { agreed, needed })
    }
}

/// None where a single key takes another off. An account with guards goes by what those agree to alone.
/// Recovery words and a passkey agree with whatever a device they let in removes, so one of those named
/// as agreeing says nothing of what anybody asked for.
async fn removals(host: &Host, account: &Account) -> Result<Begun, Error> {
    let keys = account.keys();
    if agreements_needed_to_remove_a_senior_key(keys.len()) < 2 {
        return Ok(Begun::default());
    }
    let number = account.number;
    let asked = identity_contract::ask::RemovalAgreements { account: number };
    let mut agreed = host.query(asked).await?;
    if agreed.is_empty() {
        return Ok(Begun::default());
    }
    let guards = host.query(ask::Guards {
        account: number,
        page: PageRequest::every(),
    });
    let on_paper = host.query(ask::RecoveryKeys {
        account: number,
        page: PageRequest::every(),
    });
    let (guards, on_paper) = futures::try_join!(guards, on_paper)?;
    let have_a_say = match guards.items.is_empty() {
        true => keys,
        false => &guards.items,
    };
    let is_a_devices = |held: &&Key| {
        let is_words = on_paper.items.iter().any(|words| words.key == held.key);
        !is_words & !is_a_passkey(held.scheme, held.label.as_deref())
    };
    let devices: Vec<&Key> = have_a_say.iter().filter(is_a_devices).collect();
    agreed.retain(|agreement| devices.iter().any(|held| held.key == agreement.agreeing));
    let needed = agreements_needed_to_remove_a_senior_key(have_a_say.len());
    Ok(Begun { agreed, needed })
}

/// The seat of the first of `keys` that has one.
async fn seat(host: &Host, keys: Vec<Vec<u8>>) -> Result<Option<validators_role::Role>, Error> {
    if keys.is_empty() {
        return Ok(None);
    }
    let computers = validators_role::ask::Computers {
        of: WhichComputers::These(keys),
        page: PageRequest::every(),
    };
    let computers = host.query(computers).await?;
    let mut computers = computers.items.iter().filter_map(Open::read);
    Ok(computers.find_map(|computer| computer.role))
}

async fn account(host: Host, number: u64) -> Result<Option<Row>, Error> {
    let account = host.query(ask::Get { number });
    let (account, face) = futures::try_join!(account, who(&host, number))?;
    let account = account.filter(|account| !account.revoked());
    let Some((account, face)) = account.zip(face) else {
        return Ok(None);
    };
    let keys = account.keys().iter().map(|key| key.key.clone()).collect();
    let (seat, removals) = futures::try_join!(seat(&host, keys), removals(&host, &account))?;
    let harnessed = match account.kind() {
        identity_role::Kind::Program {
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
    let device = |key: &Key| Device {
        label: key.label.clone(),
        key: key.key.clone(),
        added_at: key.added_at,
        leaving: removals.leaving(&key.key),
    };
    Ok(Some(Row {
        devices: account.keys().iter().map(device).collect(),
        face,
        seat,
        harnessed,
    }))
}

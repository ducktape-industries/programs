//! The sheet over the reader's own policies. It holds what it was given to change, never a copy of the policy it
//! changes: what is drawn is the policy as it stands with those changes, and those alone are sent.
use ownership_contract::{Op, PageRequest, Party, Policy, PolicyId, Reach, Scope, Writers, ask};
use policy_view::item::{Found, find};
use serde::{Deserialize, Serialize};
use view::host::Error;
use view::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Sheet {
    Actions(u64),
    Edit(Option<u64>),
    Remove(u64),
    Move(u64),
    Default(#[serde(with = "view::borsh_bytes")] Scope),
}

impl Default for Sheet {
    fn default() -> Self {
        Self::Edit(None)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Choice {
    #[default]
    Owner,
    Specific,
    Anyone,
}

impl Choice {
    pub(crate) const ALL: [Choice; 3] = [Self::Owner, Self::Specific, Self::Anyone];

    pub(crate) fn granted(write: &Writers) -> Self {
        match write {
            Writers::Anyone => Self::Anyone,
            Writers::Owner => Self::Owner,
            Writers::Listed(_) => Self::Specific,
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Owner => say!(only_me),
            Self::Specific => say!(specific_people),
            Self::Anyone => say!(anyone),
        }
    }

    pub(crate) fn slug(self) -> &'static str {
        match self {
            Self::Owner => "owner",
            Self::Specific => "specific",
            Self::Anyone => "anyone",
        }
    }
}

/// What is typed for one write, the write while it is out, and why the last one stopped. A form let go of lets
/// its write's answer go with it.
#[derive(Default, Serialize, Deserialize)]
pub(crate) struct Form {
    pub(crate) text: TextField,
    #[serde(skip)]
    pub(crate) sending: Option<Task<()>>,
    problem: Option<Problem>,
    #[serde(default)]
    stopped_at: String,
}

impl Form {
    pub(crate) fn holding(text: String) -> Self {
        Self {
            text: TextField::new(text),
            ..Self::default()
        }
    }

    pub(crate) fn busy(&self) -> bool {
        self.sending.is_some()
    }

    pub(crate) fn sends(&mut self, sending: Task<()>) {
        self.sending = Some(sending);
        self.problem = None;
    }

    pub(crate) fn stops(&mut self, problem: Problem) {
        self.problem = Some(problem);
        self.stopped_at = self.text.text();
    }

    /// Why the last write stopped, while the field still holds what it stopped at.
    pub(crate) fn problem(&self) -> Option<&Problem> {
        let problem = self.problem.as_ref();
        problem.filter(|_| self.text.text() == self.stopped_at)
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub(crate) enum Problem {
    Empty,
    NoSuchAccount,
    SeveralAccounts,
    Refused(String),
}

/// How many items are on a policy, counted no further than one page of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Items {
    counted: usize,
    goes_on: bool,
}

impl Items {
    async fn on(host: Host, policy: PolicyId) -> Result<Items, Error> {
        let page = PageRequest::first(store::LISTED);
        let linked = host.query(ask::Linked { policy, page }).await?;
        Ok(Items {
            counted: linked.items.len(),
            goes_on: linked.next.is_some(),
        })
    }

    pub(crate) fn said(&self) -> String {
        match self.goes_on {
            true => say!(counted_items, counted = self.counted),
            false => say!(count_of_items, count = self.counted),
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct OpenSheet {
    pub(crate) sheet: Sheet,
    pub(crate) form: Form,
    named: String,
    pub(crate) picked: Option<Choice>,
    #[serde(with = "view::borsh_bytes")]
    added: Vec<Party>,
    #[serde(with = "view::borsh_bytes")]
    removed: Vec<Party>,
    pub(crate) person: Form,
    #[serde(skip)]
    pub(crate) items: Reread<Items>,
}

impl OpenSheet {
    pub(crate) fn new(sheet: Sheet, named: Option<&str>) -> Self {
        let name = Form::holding(named.unwrap_or_default().to_owned());
        Self {
            sheet,
            named: named.unwrap_or_default().to_owned(),
            form: name,
            ..Self::default()
        }
    }

    pub(crate) fn grant(&self, policy: Option<&Policy>) -> Choice {
        let stands = policy.map(|policy| Choice::granted(&policy.write));
        self.picked.or(stands).unwrap_or_default()
    }

    pub(crate) fn listed(&self, policy: Option<&Policy>) -> Vec<Party> {
        let stand = stand_on(policy);
        let kept = stand.iter().filter(|party| !self.removed.contains(party));
        let added = self.added.iter().filter(|party| !stand.contains(party));
        kept.chain(added).cloned().collect()
    }

    fn write(&self) -> Writers {
        match self.grant(None) {
            Choice::Anyone => Writers::Anyone,
            Choice::Owner => Writers::Owner,
            Choice::Specific => Writers::Listed(self.listed(None)),
        }
    }

    /// What Save sends: nothing where nothing was changed, and otherwise the name and the people this sheet
    /// changed, with who may write where that was picked anew.
    pub(crate) fn saves(&self, policy: Option<&Policy>) -> Option<Op> {
        let name = self.form.text.text().trim().to_owned();
        let Some(policy) = policy else {
            let write = self.write();
            return Some(Op::Create { name, write });
        };
        let renamed = Some(name).filter(|name| *name != self.named);
        let grant = self.grant(Some(policy));
        let stand = stand_on(Some(policy));
        let (add, remove) = match grant {
            Choice::Specific => (
                without(&self.added, |party| stand.contains(party)),
                without(&self.removed, |party| !stand.contains(party)),
            ),
            Choice::Owner | Choice::Anyone => (Vec::new(), Vec::new()),
        };
        if grant != Choice::granted(&policy.write) {
            let to = match grant {
                Choice::Anyone => Reach::Anyone,
                Choice::Owner => Reach::Owner,
                Choice::Specific => Reach::Listed,
            };
            return Some(Op::Regrant {
                policy: policy.id,
                name: renamed,
                to,
                add,
                remove,
            });
        }
        let changed = renamed.is_some() || !add.is_empty() || !remove.is_empty();
        changed.then_some(Op::Amend {
            policy: policy.id,
            name: renamed,
            add,
            remove,
        })
    }

    pub(crate) fn read_items(&mut self, cx: &mut Context<Self>) {
        let (Sheet::Remove(policy) | Sheet::Move(policy)) = self.sheet else {
            return;
        };
        cx.reread(
            self,
            |open| &mut open.items,
            |_, reading| Items::on(reading.host(), policy),
            Self::read_items,
        );
    }

    pub(crate) fn look_up(&mut self, cx: &mut Context<Self>) {
        if self.person.busy() {
            return;
        }
        let typed = self.person.text.text().trim().to_string();
        if typed.is_empty() {
            self.person.stops(Problem::Empty);
            return cx.notify();
        }
        let looking = cx.land(find(cx.host(), typed), |open, found, cx| {
            open.person.sending = None;
            match found {
                Ok(Found::Party(party, _)) => open.add(party),
                Ok(Found::Nobody) => open.person.stops(Problem::NoSuchAccount),
                Ok(Found::Several) => open.person.stops(Problem::SeveralAccounts),
                Err(refusal) => {
                    let said = design::sentence(&refusal);
                    open.person.stops(Problem::Refused(said));
                }
            }
            cx.notify();
        });
        self.person.sends(looking);
        cx.notify();
    }

    fn add(&mut self, party: Party) {
        self.removed.retain(|removed| *removed != party);
        if !self.added.contains(&party) {
            self.added.push(party);
        }
        self.person.text.reset("");
    }

    pub(crate) fn remove(&mut self, party: &Party) {
        self.added.retain(|added| added != party);
        if !self.removed.contains(party) {
            self.removed.push(party.clone());
        }
    }
}

fn stand_on(policy: Option<&Policy>) -> &[Party] {
    match policy.map(|policy| &policy.write) {
        Some(Writers::Listed(parties)) => parties,
        Some(Writers::Anyone | Writers::Owner) | None => &[],
    }
}

fn without(parties: &[Party], known: impl Fn(&Party) -> bool) -> Vec<Party> {
    let left = parties.iter().filter(|party| !known(party));
    left.cloned().collect()
}

//! One team read for its page: its name and who manages it, its members and the policies it owns, each listing a page
//! at a time.
use ownership_role::{GroupId, Grouped, PageRequest, Party, Policy, WhichGroup, WhichMembers, ask};
use view::Paged;
use view::prelude::*;

pub(crate) struct OpenTeam {
    pub(crate) id: GroupId,
    pub(crate) team: Reread<Option<Grouped>>,
    pub(crate) members: Paged<u64, OpenTeam>,
    pub(crate) policies: Paged<Policy, OpenTeam>,
}

pub(crate) fn members(open: &mut OpenTeam) -> Option<&mut Paged<u64, OpenTeam>> {
    Some(&mut open.members)
}

pub(crate) fn policies(open: &mut OpenTeam) -> Option<&mut Paged<Policy, OpenTeam>> {
    Some(&mut open.policies)
}

impl OpenTeam {
    pub(crate) fn open(id: GroupId, cx: &mut App) -> Entity<Self> {
        cx.new(|cx| {
            let ask_members = move |reading: &Reading, after| {
                let page = PageRequest { after, limit: None };
                let asked = reading.host().query(ask::GroupWith {
                    of: WhichGroup::Number(id),
                    members: WhichMembers::All(page),
                });
                async move {
                    let team = asked.await?.and_then(|team| team.read());
                    let members = team.map(|team| team.members);
                    Ok(members.map_or((Vec::new(), None), |page| (page.items, page.next)))
                }
            };
            let ask_policies = move |reading: &Reading, after| {
                let asked = reading.host().query(ask::Policies {
                    owner: Party::Group(id),
                    page: PageRequest { after, limit: None },
                });
                async move { asked.await.map(|page| (page.items, page.next)) }
            };
            let mut open = Self {
                id,
                team: Reread::default(),
                members: Paged::new(ask_members, members, cx),
                policies: Paged::new(ask_policies, policies, cx),
            };
            open.read_team(cx);
            open
        })
    }

    pub(crate) fn read_team(&mut self, cx: &mut Context<Self>) {
        let named = ask::GroupWith {
            of: WhichGroup::Number(self.id),
            members: WhichMembers::These(Vec::new()),
        };
        self.team = Reread::default();
        cx.stand(
            self,
            |open| &mut open.team,
            named,
            |team| team.and_then(|team| team.read()),
            |_, _| {},
        );
    }

    pub(crate) fn read_members(&mut self, cx: &mut Context<Self>) {
        self.members.reread(cx);
    }

    pub(crate) fn read_policies(&mut self, cx: &mut Context<Self>) {
        self.policies.reread(cx);
    }
}

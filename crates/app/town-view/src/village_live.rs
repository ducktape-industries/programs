//! Adapt the verified roster to the residents the page paints: every placed,
//! non-revoked agent, each with its own conversation actions.
use crate::{
    Town,
    navigation::Talk,
    village::{Key, Point},
    village_data as data,
    village_ui::Resident,
};

pub(crate) use crate::village_refresh::Live;

/// Harness lists every open conversation, over a thousand for one agent. A
/// dialogue offers the DM and at most this many bound places, the most
/// recently active first.
const PLACES: usize = 3;

impl Town {
    pub(crate) fn assemble_village(&mut self, snapshot: &data::Snapshot) {
        self.runtime.village.scene = Some(snapshot.clone());
        self.runtime.resident_metadata.members(&snapshot.agents);
        let mut plan = self.runtime.resident_metadata.plan();
        // Preserve the placement contract while owner metadata is unavailable.
        if plan.placements.is_empty() && plan.overflow.is_empty() {
            let unresolved = snapshot
                .agents
                .iter()
                .filter(|a| a.account != 0 && a.standing != data::Standing::Revoked)
                .map(|a| (a.account, crate::resident_seats::Status::Unresolved))
                .collect();
            plan = crate::resident_seats::plan(&unresolved, &Default::default());
        }
        let mut residents = Vec::new();
        for agent in snapshot
            .agents
            .iter()
            .filter(|a| a.standing != data::Standing::Revoked)
        {
            let Some(placement) = plan.placements.get(&agent.account) else {
                continue;
            };
            let mut places = Vec::new();
            for c in agent.conversations.iter().filter(|c| c.bound) {
                let action = Talk::Place(c.place.clone());
                if action
                    .link(&self.runtime.session.chain_id, self.runtime.session.account)
                    .is_some()
                {
                    places.push((c, action));
                }
            }
            places.sort_by_key(|(c, _)| std::cmp::Reverse((c.last_height, c.id)));
            let mut actions = vec![("Talk".to_owned(), Talk::Direct(agent.account))];
            for (c, action) in places.into_iter().take(PLACES) {
                actions.push((format!("Conversation {} · {}", c.id, c.place), action));
            }
            residents.push(Resident {
                key: Key::Agent(agent.account),
                feet: Point::new(placement.slot.feet.0, placement.slot.feet.1),
                name: format!("{} · #{}", agent.name, agent.account),
                actions,
            });
        }
        self.runtime.village.resident_status = if plan.provisional() {
            format!(
                "{} resident records unresolved · placement provisional",
                plan.unresolved.len()
            )
        } else {
            String::new()
        };
        let rejected = self.runtime.resident_metadata.errors().count();
        if rejected != 0 {
            if !self.runtime.village.resident_status.is_empty() {
                self.runtime.village.resident_status.push_str(" · ");
            }
            self.runtime.village.resident_status.push_str(&format!(
                "{rejected} resident records could not be verified"
            ));
        }
        self.runtime.residents = residents;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conversation(id: u64, place: &str, bound: bool, last_height: u64) -> data::Conversation {
        data::Conversation {
            id,
            place: place.into(),
            title: format!("conversation {id}"),
            topic: None,
            bound,
            activity: data::Activity::Idle,
            last_height,
        }
    }

    fn agent(account: u64, name: &str, standing: data::Standing) -> data::Agent {
        data::Agent {
            account,
            name: name.into(),
            manager: 17,
            standing,
            configuration_problem: None,
            current: None,
            conversations: Vec::new(),
        }
    }

    fn assembled(agents: Vec<data::Agent>) -> Vec<Resident> {
        let mut town = Town::default();
        town.runtime.session = crate::tests::session(98);
        town.assemble_village(&data::Snapshot {
            agents,
            ..Default::default()
        });
        town.runtime.residents
    }

    #[test]
    fn every_placed_agent_not_only_chief_is_a_talkable_resident() {
        let residents = assembled(vec![
            agent(17, "chief", data::Standing::Active),
            agent(21, "tech", data::Standing::Suspended),
            agent(25, "gone", data::Standing::Revoked),
        ]);
        let keys: Vec<_> = residents.iter().map(|r| r.key.clone()).collect();
        assert_eq!(keys, [Key::Agent(17), Key::Agent(21)]);
        assert_eq!(residents[1].name, "tech · #21");
        let talk = [("Talk".to_owned(), Talk::Direct(21))];
        assert_eq!(residents[1].actions, talk);
        assert_ne!(residents[0].feet, residents[1].feet);
    }

    #[test]
    fn a_dialogue_offers_the_dm_and_the_most_recent_bound_places() {
        let mut reviewer = agent(56, "reviewer", data::Standing::Active);
        reviewer.conversations = vec![
            conversation(1, "chat/forge:programs:1", true, 10),
            conversation(2, "chat/forge:programs:2", true, 40),
            conversation(3, "chat/j-3", false, 90),
            conversation(4, "chat/dm-21-56", true, 80),
            conversation(5, "chat/j-5/7", true, 30),
            conversation(6, "chat/j-6", true, 20),
        ];
        let residents = assembled(vec![reviewer]);
        let labels: Vec<_> = residents[0]
            .actions
            .iter()
            .map(|(label, _)| label.as_str())
            .collect();
        assert_eq!(
            labels,
            [
                "Talk",
                "Conversation 2 · chat/forge:programs:2",
                "Conversation 5 · chat/j-5/7",
                "Conversation 6 · chat/j-6",
            ]
        );
    }
}
